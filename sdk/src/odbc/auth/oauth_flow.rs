//! OAuth2 token acquisition, mid-session refresh, and the refresh/retry policy.

use std::sync::Mutex;
use std::time::Duration;

use flex_odbc_proto::{
    AuthMaterial, Diagnostic, GetInfoResponse, OAuth2Auth, OAuth2Provider, OperationResponse,
    RefreshAuthRequest, request, response, zeroize_body,
};

use crate::connstr::ConnectionString;
use crate::error::IpcError;
use crate::oauth::browser::BrowserLauncher;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::oauth::config::{ExpiryMode, Flow, OAuth2Config};
use crate::oauth::device::{DeviceCodeClock, DeviceCodePresenter};
use crate::oauth::http::{ExchangeCancel, FormRequest, HttpTransport};
use crate::oauth::pkce::{self, CodeVerifier};
use crate::oauth::{ConnectCancel, InteractiveConsent, device, discovery, token};
use crate::odbc::diag::sidecar_communication_message;
use crate::secret::Secret;
use crate::sync::MutexExt;

use super::material::{ResolvedAuth, validate_material};
use super::seams::Seams;
use super::{AuthError, STATE_AUTHORIZATION, STATE_PROTOCOL, STATE_TIMEOUT, STATE_TRANSPORT};

/// The endpoints a flow needs after discovery fills any absent value.
#[derive(Debug)]
pub(crate) struct Endpoints {
    pub(crate) issuer: Option<String>,
    pub(crate) authorization: Option<String>,
    pub(crate) token: String,
    pub(crate) device_authorization: Option<String>,
    /// Whether the token endpoint came from discovery rather than an explicit
    /// `OAuth2TokenEndpoint` (ADR 0009 decision 6).
    pub(crate) token_discovered: bool,
    /// The discovery point the endpoints came from, for the one best-effort
    /// re-fetch after a token transport failure.
    pub(crate) discovery: Option<discovery::DiscoveryPoint>,
}

/// Resolve the token endpoint (and the flow's other endpoint), fetching OIDC
/// discovery only when an endpoint is absent.
pub(crate) fn resolve_endpoints(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    discovery_clock: &dyn Fn() -> Duration,
    cancel: &dyn Fn() -> bool,
) -> Result<Endpoints, AuthError> {
    // A pre-acquired refresh token runs the refresh grant, which needs only the
    // token endpoint; no other endpoint is part of that flow.
    let needs_authorization =
        config.flow == Flow::AuthorizationCode && config.refresh_token.is_none();
    let needs_device = config.flow == Flow::DeviceCode && config.refresh_token.is_none();
    let endpoints = if let Some(token) = config.token_endpoint.clone()
        && (!needs_authorization || config.authorization_endpoint.is_some())
        && (!needs_device || config.device_authorization_endpoint.is_some())
    {
        Endpoints {
            issuer: config.issuer.clone(),
            authorization: config.authorization_endpoint.clone(),
            token,
            device_authorization: config.device_authorization_endpoint.clone(),
            token_discovered: false,
            discovery: None,
        }
    } else {
        // The discovery point is an explicit discovery URL, else an issuer;
        // discovery never runs when the explicit or sidecar endpoints already
        // satisfy the flow (the branch above).
        let point = discovery::DiscoveryPoint::new(
            config.discovery_url.as_deref(),
            config.issuer.as_deref(),
        )
        .ok_or_else(|| {
            AuthError::config(
                "the OAuth2 flow requires an endpoint, discovery_url, or issuer for discovery",
            )
        })?;
        let metadata = discovery::discover(
            &point,
            transport,
            config.http_timeout,
            discovery_clock,
            cancel,
        )?;
        Endpoints {
            issuer: Some(metadata.issuer),
            authorization: config
                .authorization_endpoint
                .clone()
                .or(metadata.authorization_endpoint),
            token: config
                .token_endpoint
                .clone()
                .unwrap_or(metadata.token_endpoint),
            device_authorization: config
                .device_authorization_endpoint
                .clone()
                .or(metadata.device_authorization_endpoint),
            token_discovered: config.token_endpoint.is_none(),
            discovery: Some(point),
        }
    };

    // The authorization-code flow cannot run without its endpoint (ADR 0009
    // decision 6); the device flow checks its own endpoint only once a request
    // is actually needed, so a cached token still short-circuits.
    if needs_authorization && endpoints.authorization.is_none() {
        return Err(AuthError::protocol(
            "the OIDC discovery document is missing the required 'authorization_endpoint' field",
        ));
    }

    Ok(endpoints)
}

/// One acquired OAuth2 token and the cache partition it occupies.
///
/// `cache_key` is `None` for a pre-acquired access token, which has no cache
/// entry to evict when the data source later rejects it. `config`,
/// `token_endpoint`, and `refresh_token` are retained so the connection can
/// refresh mid-session (ADR 0009 decision 6).
pub(crate) struct TokenAcquisition {
    pub auth: ResolvedAuth,
    pub cache_key: Option<CacheKey>,
    pub config: OAuth2Config,
    pub token_endpoint: Option<String>,
    pub refresh_token: Option<Secret<String>>,
}

/// The device-grant seams one acquisition uses (RFC 8628).
///
/// The presenter and clock are process-global installable seams in tests; the
/// browser is the same launcher the authorization-code consent uses.
pub(crate) struct DeviceFlowSeams<'a> {
    pub presenter: &'a dyn DeviceCodePresenter,
    /// `None` lets production start its clock from the device authorization
    /// response time; tests install a scripted clock.
    pub clock: Option<&'a dyn DeviceCodeClock>,
    pub browser: &'a dyn BrowserLauncher,
}

/// The interactive seams one acquisition may use: authorization-code consent
/// and the device-grant presenter, clock, and browser.
pub(crate) struct AcquisitionSeams<'a> {
    pub interactive: Option<&'a dyn InteractiveConsent>,
    pub device: Option<DeviceFlowSeams<'a>>,
    /// The DBC's connect-in-progress signal; a cancel wakes an interactive
    /// wait without a sidecar frame (ADR 0009 decision 11).
    pub cancel: Option<&'a ConnectCancel>,
    /// The discovery TTL clock (the environment's seam).
    pub discovery_clock: &'a dyn Fn() -> Duration,
}

/// Classify a token-exchange result against the connect window.
///
/// A signalled window that aborted the exchange is the connect's own `HY008`,
/// not a transport failure: the host-side cancel won before any endpoint
/// result existed, and no discovery re-fetch may run for it (ADR 0009
/// decisions 7 and 11).
fn cancelled_acquisition(
    cancel: Option<&dyn ExchangeCancel>,
    result: Result<token::AccessToken, AuthError>,
) -> Result<token::AccessToken, AuthError> {
    match result {
        Err(_) if cancel.is_some_and(|window| window.is_cancelled()) => Err(AuthError::timeout(
            "the OAuth2 token acquisition was canceled",
        )),
        other => other,
    }
}

/// Acquire one OAuth2 access token for the host connect slice (ADR 0009
/// decisions 5-7).
///
/// The pre-connect auth-config merge resolves the configuration; callers pass
/// the parsed config, the HTTP transport, the process-global cache, the current
/// Unix time, the application `UID`, the completion-mode consent policy, and
/// the interactive seams the flow needs.
pub(crate) fn acquire_oauth2(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    cache: &TokenCache,
    now: u64,
    uid: Option<&str>,
    allow_interactive: bool,
    seams: &AcquisitionSeams<'_>,
) -> Result<TokenAcquisition, AuthError> {
    // A pre-acquired access token skips discovery and acquisition entirely.
    if let Some(access_token) = &config.access_token {
        return Ok(preacquired_acquisition(config, access_token));
    }

    let cancel_predicate = || seams.cancel.is_some_and(|window| window.is_cancelled());
    let endpoints = resolve_endpoints(config, transport, seams.discovery_clock, &cancel_predicate)?;
    let token_discovered = endpoints.token_discovered;
    let token_endpoint = endpoints.token.clone();
    let issuer = endpoints.issuer.clone();
    let key = CacheKey::new(
        issuer.as_deref().unwrap_or(&token_endpoint),
        config.client_id.as_deref().unwrap_or_default(),
        config.scope.as_deref().unwrap_or_default(),
        config.flow,
        config.client_secret.as_ref(),
        uid,
    );

    // A transport failure against a discovered token endpoint forces one
    // best-effort metadata re-fetch of the same discovery point; the original
    // error is still returned and the token request is never retried
    // (ADR 0009 decision 6).
    let refetch_point = endpoints.discovery.clone();
    let refetch_clock = seams.discovery_clock;
    let refetch = discovery::TokenFailureRefetch::new(
        discovery::global_cache(),
        refetch_point,
        transport,
        config.http_timeout,
        refetch_clock,
        &cancel_predicate,
    );

    // A connect cancel aborts an in-flight token POST through the same
    // whole-exchange seam the mid-session refresh uses (ADR 0009 decision 11).
    let cancel = seams.cancel.map(|window| window as &dyn ExchangeCancel);
    let exchange = TokenExchange {
        config,
        transport,
        token_endpoint: &token_endpoint,
        token_discovered,
        refetch: &refetch,
        cancel,
        seams,
        allow_interactive,
        endpoints: &endpoints,
    };

    let entry = cache.acquire(
        &cancel_predicate,
        &key,
        now,
        allow_interactive,
        || exchange.exchange(),
        |refresh_token| exchange.refresh(refresh_token),
    );
    // A cancel that wins anywhere in the acquisition is the connect's `HY008`,
    // whatever the inner call reported; the exchange itself already avoids the
    // discovery re-fetch above (ADR 0009 decision 11).
    let entry = match entry {
        Ok(entry) => entry,
        Err(_) if cancel.is_some_and(|window| window.is_cancelled()) => {
            return Err(AuthError::timeout(
                "the OAuth2 token acquisition was canceled",
            ));
        }
        Err(error) => return Err(error),
    };

    Ok(TokenAcquisition {
        auth: ResolvedAuth::OAuth2 {
            access_token: entry.access_token.clone(),
            token_type: entry.token_type.clone(),
            expires_at_unix_seconds: entry.expires_at as i64,
            scope: if entry.scope.is_empty() {
                config.scope.clone().unwrap_or_default()
            } else {
                entry.scope.clone()
            },
            issuer: issuer.unwrap_or_default(),
        },
        cache_key: Some(key),
        config: config.clone(),
        token_endpoint: Some(token_endpoint),
        refresh_token: entry
            .refresh_token
            .clone()
            .or_else(|| config.refresh_token.clone()),
    })
}

/// Build the acquisition for a pre-acquired access token, which skips
/// discovery and acquisition entirely.
fn preacquired_acquisition(
    config: &OAuth2Config,
    access_token: &Secret<String>,
) -> TokenAcquisition {
    TokenAcquisition {
        auth: ResolvedAuth::OAuth2 {
            access_token: access_token.clone(),
            token_type: "Bearer".to_owned(),
            expires_at_unix_seconds: 0,
            scope: config.scope.clone().unwrap_or_default(),
            issuer: config.issuer.clone().unwrap_or_default(),
        },
        cache_key: None,
        config: config.clone(),
        token_endpoint: config.token_endpoint.clone(),
        refresh_token: config.refresh_token.clone(),
    }
}

/// The token-exchange context shared by the cache-miss and refresh closures.
struct TokenExchange<'a> {
    config: &'a OAuth2Config,
    transport: &'a dyn HttpTransport,
    token_endpoint: &'a str,
    token_discovered: bool,
    refetch: &'a discovery::TokenFailureRefetch<'a>,
    cancel: Option<&'a dyn ExchangeCancel>,
    seams: &'a AcquisitionSeams<'a>,
    allow_interactive: bool,
    endpoints: &'a Endpoints,
}

impl TokenExchange<'_> {
    /// Exchange the configured grant for a token, guarding a transport failure
    /// with the discovery re-fetch.
    fn exchange(&self) -> Result<token::AccessToken, AuthError> {
        if let Some(refresh_token) = &self.config.refresh_token {
            let mut request =
                token::refresh_request(self.config, self.token_endpoint, refresh_token.expose())?;
            return self.guarded(self.exchange_request(&mut request));
        }
        match self.config.flow {
            Flow::ClientCredentials => {
                let mut request =
                    token::client_credentials_request(self.config, self.token_endpoint)?;
                self.guarded(self.exchange_request(&mut request))
            }
            Flow::AuthorizationCode => self.exchange_authorization_code(),
            Flow::DeviceCode => self.exchange_device_code(),
        }
    }

    /// Run one token POST under the connect cancel window.
    fn exchange_request(&self, request: &mut FormRequest) -> Result<token::AccessToken, AuthError> {
        cancelled_acquisition(
            self.cancel,
            token::exchange(
                self.transport,
                request,
                self.config.http_timeout,
                &self.config.token_response_fields,
                self.cancel,
            ),
        )
    }

    /// Guard a token result with the discovery re-fetch.
    fn guarded(
        &self,
        token: Result<token::AccessToken, AuthError>,
    ) -> Result<token::AccessToken, AuthError> {
        self.refetch.guard(self.token_discovered, token)
    }

    /// Exchange an authorization-code grant after interactive consent.
    fn exchange_authorization_code(&self) -> Result<token::AccessToken, AuthError> {
        let Some(interactive) = self.seams.interactive else {
            return Err(AuthError::authorization(
                "interactive consent is required for the OAuth2 authorization-code flow",
            ));
        };
        if !self.allow_interactive {
            return Err(AuthError::authorization(
                "interactive consent is required for the OAuth2 authorization-code flow",
            ));
        }
        let verifier = CodeVerifier::generate()?;
        let state = pkce::generate_state()?;
        let mut endpoint_config = self.config.clone();
        endpoint_config.authorization_endpoint = self.endpoints.authorization.clone();
        let url = pkce::authorization_url(&endpoint_config, &verifier, &state)?;
        let grant = interactive.authorize(&url, &state, &verifier)?;
        let mut exchange_config = self.config.clone();
        exchange_config.redirect_uri = grant.redirect_uri;
        let mut request = token::authorization_code_request(
            &exchange_config,
            self.token_endpoint,
            grant.code.expose(),
            verifier.expose(),
        )?;
        self.guarded(self.exchange_request(&mut request))
    }

    /// Run the device-authorization grant.
    fn exchange_device_code(&self) -> Result<token::AccessToken, AuthError> {
        // The consent check runs before the device authorization
        // request, so a NOPROMPT connect issues no code.
        if !self.allow_interactive {
            return Err(AuthError::authorization(
                "interactive consent is required for the OAuth2 device authorization grant",
            ));
        }
        let Some(device_seams) = self.seams.device.as_ref() else {
            return Err(AuthError::protocol(
                "the OAuth2 device-flow seams are unavailable",
            ));
        };
        let device_endpoint = discovery::device_authorization_endpoint(
            self.endpoints.device_authorization.as_deref(),
        )?;
        // Only the token poll triggers the re-fetch; a failed
        // device-authorization request is not a token request.
        let authorization =
            device::request_authorization(self.config, self.transport, device_endpoint)?;
        let token = cancelled_acquisition(
            self.cancel,
            device::poll(
                self.config,
                self.transport,
                self.token_endpoint,
                &authorization,
                &device::DeviceRunner {
                    presenter: device_seams.presenter,
                    clock: device_seams.clock,
                    browser: device_seams.browser,
                    cancel: self.seams.cancel,
                },
            ),
        );
        self.guarded(token)
    }

    /// Exchange a refresh token for a new access token.
    fn refresh(&self, refresh_token: &str) -> Result<token::AccessToken, AuthError> {
        let token = token::refresh_request(self.config, self.token_endpoint, refresh_token)
            .and_then(|mut request| self.exchange_request(&mut request));
        self.guarded(token)
    }
}

/// The per-connection state a mid-session access-token refresh needs
/// (ADR 0009 decision 6).
///
/// The tokens are secret; `Debug` prints only the endpoint and partition.
pub(crate) struct RefreshContext {
    config: OAuth2Config,
    token_endpoint: Option<String>,
    cache_key: Option<CacheKey>,
    issuer: String,
    current: Mutex<Secret<String>>,
    refresh_token: Mutex<Option<Secret<String>>>,
    /// The host-side acquisition window a DBC cancel signals (ARC007). The
    /// blocking `POST` observes it, and it wraps the refresh frame; each of
    /// the frame and retry boundaries closes it atomically with the cancel
    /// check. `SQLCancelHandle(SQL_HANDLE_DBC, ...)` returns `SQL_SUCCESS`
    /// with no DBC diagnostic while it is open (ADR 0009 decisions 6 and 11).
    host: ConnectCancel,
    /// The environment's OAuth2 seams (transport and token clock).
    seams: Seams,
}

impl RefreshContext {
    pub(crate) fn new(
        config: OAuth2Config,
        token_endpoint: Option<String>,
        cache_key: Option<CacheKey>,
        access_token: Secret<String>,
        refresh_token: Option<Secret<String>>,
        issuer: String,
        seams: Seams,
    ) -> Self {
        Self {
            config,
            token_endpoint,
            cache_key,
            issuer,
            current: Mutex::new(access_token),
            refresh_token: Mutex::new(refresh_token),
            host: ConnectCancel::new(),
            seams,
        }
    }

    /// Open the host-side acquisition window. The guard closes it on every
    /// return, including an unwinding panic caught at the FFI boundary.
    pub(crate) fn begin_host_work(&self) -> HostWorkGuard<'_> {
        self.host.begin();
        HostWorkGuard(self)
    }

    fn finish_host_work(&self) {
        self.host.finish();
    }

    /// Signal the host-side acquisition window. Returns whether it was open; a
    /// signal after the retry began is the sidecar's in-flight path instead.
    pub(crate) fn signal_host_work(&self) -> bool {
        self.host.signal()
    }

    /// Close the host-side acquisition window, atomically reporting whether a
    /// cancel was signalled while it was open. A signal after this close is
    /// advisory; the acquisition won the race.
    pub(crate) fn close_host_work(&self) -> bool {
        self.host.close()
    }

    /// Whether a cancel won the host-side acquisition window.
    pub(crate) fn host_work_cancelled(&self) -> bool {
        self.host.is_cancelled()
    }

    /// The blocking exchange's cancellation seam.
    fn cancel_signal(&self) -> &dyn ExchangeCancel {
        &self.host
    }

    fn rejected(&self) -> Secret<String> {
        Secret::new(self.current.lock_recover().expose().clone())
    }

    fn fallback_refresh(&self) -> Option<Secret<String>> {
        self.refresh_token
            .lock_recover()
            .as_ref()
            .map(|token| Secret::new(token.expose().clone()))
    }

    fn replace(&self, access_token: Secret<String>, refresh_token: Option<Secret<String>>) {
        *self.current.lock_recover() = access_token;
        *self.refresh_token.lock_recover() = refresh_token;
    }
}

/// Closes a [`RefreshContext`] host-side acquisition window when dropped.
pub(crate) struct HostWorkGuard<'a>(&'a RefreshContext);

impl Drop for HostWorkGuard<'_> {
    fn drop(&mut self) {
        self.0.finish_host_work();
    }
}

impl std::fmt::Debug for RefreshContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RefreshContext")
            .field("token_endpoint", &self.token_endpoint)
            .field("cache_key", &self.cache_key)
            .finish_non_exhaustive()
    }
}

/// The access token a mid-session refresh produced, with the metadata the
/// `refresh_auth` frame carries.
pub(crate) struct RefreshedToken {
    pub access_token: Secret<String>,
    pub token_type: String,
    pub expires_at_unix_seconds: i64,
    pub scope: String,
    pub issuer: String,
}

/// Why a mid-operation refresh stage failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefreshFailure {
    /// The host-side acquisition window ran out (`SQL_ATTR_LOGIN_TIMEOUT`).
    AcquisitionTimeout,
    /// The token acquisition itself failed.
    AcquisitionFailure,
    /// The sidecar rejected the `refresh_auth` frame.
    Rejected,
    /// The `refresh_auth` reply was malformed.
    Malformed,
    /// The transport failed during the refresh or the retry.
    Transport,
    /// A cancel won before the retry.
    Cancelled,
}

/// The outcome of one `refresh_auth` exchange.
pub(crate) enum RefreshReply {
    /// The sidecar replaced the held token.
    Accepted,
    /// The sidecar answered `success = false`. `sql_state` is the server's
    /// state verbatim, which may be empty.
    Rejected {
        sql_state: String,
        message: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The reply body was not a `RefreshAuthResponse`.
    Malformed,
    /// The sidecar answered the refresh as a canceled operation (`HY008`).
    Cancelled,
}

/// The refresh/retry policy for a rejected access token, owned by the ODBC
/// layer (ADR 0009 decision 6).
///
/// The transport only carries envelopes; this type decides when a `28000`
/// reply triggers a refresh, classifies the `refresh_auth` reply, and maps each
/// failure onto the SQLSTATE the original operation reports. It also drives the
/// one retry, sending through the caller's closure so it never touches the
/// transport directly.
pub(crate) struct RetryPolicy;

impl RetryPolicy {
    /// The SQLSTATE the original operation reports for `failure`.
    pub(crate) fn sql_state(failure: RefreshFailure, server_state: &str) -> &str {
        match failure {
            RefreshFailure::AcquisitionTimeout | RefreshFailure::Cancelled => "HY008",
            RefreshFailure::AcquisitionFailure => STATE_AUTHORIZATION,
            RefreshFailure::Rejected => {
                if server_state.is_empty() {
                    STATE_PROTOCOL
                } else {
                    server_state
                }
            }
            RefreshFailure::Malformed => STATE_PROTOCOL,
            RefreshFailure::Transport => STATE_TRANSPORT,
        }
    }

    /// Whether a reply carries the OAuth2 rejection a refresh is triggered by.
    pub(crate) fn is_refresh_trigger(body: &response::Body) -> bool {
        match body {
            response::Body::Operation(operation) => {
                !operation.success && operation.sql_state == STATE_AUTHORIZATION
            }
            response::Body::GetInfo(reply) => {
                !reply.success && reply.sql_state == STATE_AUTHORIZATION
            }
            _ => false,
        }
    }

    /// Map a `refresh_auth` reply onto its outcome.
    pub(crate) fn classify_refresh_reply(body: response::Body) -> RefreshReply {
        match body {
            response::Body::RefreshAuth(reply) if reply.success => RefreshReply::Accepted,
            response::Body::RefreshAuth(reply) => RefreshReply::Rejected {
                sql_state: reply.sql_state,
                message: if reply.error_message.is_empty() {
                    "The sidecar rejected the refreshed access token".to_owned()
                } else {
                    reply.error_message
                },
                diagnostics: reply.diagnostics,
            },
            response::Body::Operation(operation) if operation.sql_state == STATE_TIMEOUT => {
                RefreshReply::Cancelled
            }
            _ => RefreshReply::Malformed,
        }
    }

    /// Run one data request, refreshing the OAuth2 access token and retrying
    /// once when the sidecar rejected it (ADR 0009 decision 6).
    ///
    /// `send` writes one envelope and reports the reply; `internal` marks the
    /// refresh and retry frames, which carry no statement id, so a
    /// statement-level cancel stays advisory while a connection cancel still
    /// targets them. The refresh and retry are ordinary in-flight requests on
    /// the connection.
    ///
    /// The body is cloned once, before the first send, only when a refresh
    /// retry is possible (`context.is_some() && supports_refresh`); every other
    /// request moves its body. The returned flag reports whether that clone
    /// happened.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn run<Send, Shutdown>(
        connection_id: u64,
        context: Option<&RefreshContext>,
        supports_refresh: bool,
        body: request::Body,
        mut send: Send,
        shutdown: Shutdown,
    ) -> (Result<response::Body, IpcError>, bool)
    where
        Send: FnMut(request::Body, bool) -> Result<response::Body, IpcError>,
        Shutdown: Fn(),
    {
        let mut body = ZeroizeBody(Some(body));
        let retry_possible = context.is_some() && supports_refresh;
        // Keep the original for a retry only when one is possible; otherwise
        // the first send moves it and the call returns without a retry.
        let first_body = if retry_possible {
            (*body).clone()
        } else {
            let first = match send(body.take(), false) {
                Ok(first) => first,
                Err(error) => return (Err(error), false),
            };
            return (Ok(first), false);
        };
        let first = match send(first_body, false) {
            Ok(first) => first,
            Err(error) => return (Err(error), retry_possible),
        };
        let Some(context) = context else {
            return (Ok(first), retry_possible);
        };
        if !supports_refresh || !Self::is_refresh_trigger(&first) {
            return (Ok(first), retry_possible);
        }

        // The host-side acquisition window spans the token exchange and the
        // `refresh_auth` frame, so a DBC cancel that arrives anywhere before
        // the retry is observed. It needs no sidecar frame and no
        // `supports_cancel` bit; the original operation owns the `HY008`
        // record (ARC007; ADR 0009 decisions 6 and 11).
        let window = context.begin_host_work();

        let refreshed = match refresh_oauth2(context) {
            Ok(token) => token,
            Err(error) if error.sql_state == STATE_TIMEOUT => {
                return (
                    Ok(failure_body(
                        &body,
                        Self::sql_state(RefreshFailure::AcquisitionTimeout, ""),
                        "Operation canceled",
                    )),
                    retry_possible,
                );
            }
            Err(error) => {
                return (
                    Ok(failure_body(
                        &body,
                        Self::sql_state(RefreshFailure::AcquisitionFailure, ""),
                        &refresh_failure_message(&error),
                    )),
                    retry_possible,
                );
            }
        };
        // (b) The POST returned. Close the window atomically before the frame:
        // a cancel that already won suppresses the frame, and one signalled
        // after this close is advisory because the acquisition won the race.
        if context.close_host_work() {
            return (
                Ok(failure_body(
                    &body,
                    Self::sql_state(RefreshFailure::Cancelled, ""),
                    "Operation canceled",
                )),
                retry_possible,
            );
        }
        // Reopen across the in-flight frame so a cancel that arrives while it
        // is on the wire is still observed at the final close; the frame
        // itself is targeted through the existing sidecar cancel path.
        drop(window);
        let window = context.begin_host_work();

        let refresh_body = request::Body::RefreshAuth(RefreshAuthRequest {
            connection_id,
            auth: Some(OAuth2Auth {
                access_token: refreshed.access_token.expose().clone(),
                token_type: refreshed.token_type,
                expires_at_unix_seconds: refreshed.expires_at_unix_seconds,
                scope: refreshed.scope,
                issuer: refreshed.issuer,
            }),
        });
        let reply = match send(refresh_body, true) {
            Ok(reply) => Self::classify_refresh_reply(reply),
            Err(IpcError::Cancelled) => {
                return (
                    Ok(failure_body(
                        &body,
                        Self::sql_state(RefreshFailure::Cancelled, ""),
                        "Operation canceled",
                    )),
                    retry_possible,
                );
            }
            Err(error) => {
                // A missed deadline or transport failure kills the sidecar and
                // is reported as the connection state, not the operation's
                // timeout state.
                shutdown();
                return (
                    Ok(failure_body(
                        &body,
                        Self::sql_state(RefreshFailure::Transport, ""),
                        &sidecar_communication_message(" during refresh_auth", error),
                    )),
                    retry_possible,
                );
            }
        };

        match reply {
            RefreshReply::Accepted => {
                // (c) After the frame: close the window atomically before the
                // retry. A cancel that already won suppresses the retry; one
                // signalled after this close is advisory.
                if context.close_host_work() {
                    return (
                        Ok(failure_body(
                            &body,
                            Self::sql_state(RefreshFailure::Cancelled, ""),
                            "Operation canceled",
                        )),
                        retry_possible,
                    );
                }
                drop(window);
                // The retry moves the original body, so its operation shape is
                // captured first for a failure reply.
                let get_info = matches!(&*body, request::Body::GetInfo(_));
                match send(body.take(), true) {
                    Ok(reply) => (Ok(reply), retry_possible),
                    Err(IpcError::Cancelled) => (
                        Ok(failure_body_for(
                            get_info,
                            Self::sql_state(RefreshFailure::Cancelled, ""),
                            "Operation canceled",
                        )),
                        retry_possible,
                    ),
                    Err(error) => {
                        shutdown();
                        (
                            Ok(failure_body_for(
                                get_info,
                                Self::sql_state(RefreshFailure::Transport, ""),
                                &sidecar_communication_message(" during the OAuth2 retry", error),
                            )),
                            retry_possible,
                        )
                    }
                }
            }
            RefreshReply::Rejected {
                sql_state,
                message,
                diagnostics,
            } => (
                Ok(failure_body_with(
                    &body,
                    Self::sql_state(RefreshFailure::Rejected, &sql_state),
                    &message,
                    diagnostics,
                )),
                retry_possible,
            ),
            RefreshReply::Malformed => (
                Ok(failure_body(
                    &body,
                    Self::sql_state(RefreshFailure::Malformed, ""),
                    "The sidecar returned an unexpected response to refresh_auth",
                )),
                retry_possible,
            ),
            RefreshReply::Cancelled => (
                Ok(failure_body(
                    &body,
                    Self::sql_state(RefreshFailure::Cancelled, ""),
                    "Operation canceled",
                )),
                retry_possible,
            ),
        }
    }
}

/// Holds the original retry request body and zeroizes it when dropped unless
/// it has been taken for the retry send (where `Request::drop` zeroizes it).
struct ZeroizeBody(Option<request::Body>);

impl std::ops::Deref for ZeroizeBody {
    type Target = request::Body;

    #[allow(clippy::expect_used)]
    fn deref(&self) -> &request::Body {
        self.0
            .as_ref()
            .expect("the request body is present until it is taken")
    }
}

impl ZeroizeBody {
    #[allow(clippy::expect_used)]
    fn take(&mut self) -> request::Body {
        self.0
            .take()
            .expect("the request body is present until it is taken")
    }
}

impl Drop for ZeroizeBody {
    fn drop(&mut self) {
        if let Some(body) = self.0.as_mut() {
            zeroize_body(body);
        }
    }
}

/// Build a failure reply in the original operation's shape, so the caller's
/// existing handler maps it unchanged.
fn failure_body(original: &request::Body, sql_state: &str, message: &str) -> response::Body {
    failure_body_for(
        matches!(original, request::Body::GetInfo(_)),
        sql_state,
        message,
    )
}

/// [`failure_body`] for a caller that already moved the original body and only
/// knows whether it was a `get_info` request.
fn failure_body_for(get_info: bool, sql_state: &str, message: &str) -> response::Body {
    failure_body_with_for(get_info, sql_state, message, Vec::new())
}

/// [`failure_body`] carrying the reply's multi-record diagnostics.
fn failure_body_with(
    original: &request::Body,
    sql_state: &str,
    message: &str,
    diagnostics: Vec<Diagnostic>,
) -> response::Body {
    failure_body_with_for(
        matches!(original, request::Body::GetInfo(_)),
        sql_state,
        message,
        diagnostics,
    )
}

fn failure_body_with_for(
    get_info: bool,
    sql_state: &str,
    message: &str,
    diagnostics: Vec<Diagnostic>,
) -> response::Body {
    if get_info {
        response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            value: None,
            diagnostics,
        })
    } else {
        response::Body::Operation(OperationResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            diagnostics,
            ..Default::default()
        })
    }
}

/// The category-only diagnostic a failed acquisition posts; never a token or
/// raw body.
fn refresh_failure_message(error: &AuthError) -> String {
    format!("The OAuth2 access token refresh failed: {}", error.message)
}

/// Acquire a replacement access token for a rejected one (ADR 0009 decision
/// 6).
///
/// Non-interactive only: it reuses another connection's fresher token under
/// the same cache partition, or runs the refresh grant with a cached or
/// fallback refresh token. It never starts an authorization-code, device-code,
/// or client-credentials flow. An `invalid_grant` evicts the cache entry.
pub(crate) fn refresh_oauth2(context: &RefreshContext) -> Result<RefreshedToken, AuthError> {
    // A cancel that won before the token POST prevents the exchange entirely:
    // the original operation owns `HY008` and nothing goes on the wire (ARC007).
    if context.host_work_cancelled() {
        return Err(AuthError::timeout(
            "the OAuth2 access token refresh was canceled",
        ));
    }
    let now = context.seams.unix_now();
    let rejected = context.rejected();
    let fallback = context.fallback_refresh();
    let transport = context.seams.transport(&context.config.http_policy);
    let refresh = |refresh_token: &str| -> Result<token::AccessToken, AuthError> {
        // Re-check just before the POST: the cache may have done other work
        // first, and a cancel during that work must still win.
        if context.host_work_cancelled() {
            return Err(AuthError::timeout(
                "the OAuth2 access token refresh was canceled",
            ));
        }
        let Some(endpoint) = context.token_endpoint.as_deref() else {
            return Err(AuthError::authorization(
                "the OAuth2 access token was rejected and no token endpoint is available to refresh it",
            ));
        };
        let mut request = token::refresh_request(&context.config, endpoint, refresh_token)?;
        // The POST observes the same window, so a cancel aborts the blocking
        // request instead of waiting for the one whole-exchange deadline.
        let result = token::exchange(
            &*transport,
            &mut request,
            context.config.http_timeout,
            &context.config.token_response_fields,
            Some(context.cancel_signal()),
        );
        // A cancel that arrives while the POST was outstanding is observed
        // before any further work; it never leaks into a refresh frame.
        if context.host_work_cancelled() {
            return Err(AuthError::timeout(
                "the OAuth2 access token refresh was canceled",
            ));
        }
        result
    };

    let cancel_predicate = || context.host_work_cancelled();
    let entry = match context.cache_key {
        Some(key) => TokenCache::global().refresh_rejected(
            &cancel_predicate,
            &key,
            now,
            rejected.expose(),
            fallback.as_ref().map(|token| token.expose().as_str()),
            refresh,
        )?,
        None => {
            let Some(refresh_token) = fallback.as_ref() else {
                return Err(AuthError::authorization(
                    "the OAuth2 access token was rejected and no refresh token is available",
                ));
            };
            let refresh_token = refresh_token.expose();
            let token = refresh(refresh_token)?;
            return Ok(finish_refresh(context, &token, now, refresh_token));
        }
    };

    let refreshed = RefreshedToken {
        access_token: entry.access_token.clone(),
        token_type: entry.token_type.clone(),
        expires_at_unix_seconds: entry.expires_at as i64,
        scope: if entry.scope.is_empty() {
            context.config.scope.clone().unwrap_or_default()
        } else {
            entry.scope.clone()
        },
        issuer: context.issuer.clone(),
    };
    context.replace(refreshed.access_token.clone(), entry.refresh_token.clone());
    Ok(refreshed)
}

fn finish_refresh(
    context: &RefreshContext,
    token: &token::AccessToken,
    now: u64,
    used_refresh: &str,
) -> RefreshedToken {
    let expires_at = token
        .expires_in
        .map(|value| match token.expiry_mode {
            ExpiryMode::RelativeSeconds => now.saturating_add(value),
            ExpiryMode::AbsoluteUnixSeconds => value,
        })
        .unwrap_or(0);
    let scope = token
        .scope
        .clone()
        .unwrap_or_else(|| context.config.scope.clone().unwrap_or_default());
    let rotated = token
        .refresh_token
        .clone()
        .or_else(|| Some(Secret::new(used_refresh.to_owned())));
    let refreshed = RefreshedToken {
        access_token: token.access_token.clone(),
        token_type: token.token_type.clone(),
        expires_at_unix_seconds: expires_at as i64,
        scope,
        issuer: context.issuer.clone(),
    };
    context.replace(refreshed.access_token.clone(), rotated);
    refreshed
}

/// Build the OAuth2 configuration from the sidecar provider and the host-side
/// keys, then acquire one access token.
///
/// The sidecar is the only source of provider and client configuration; the
/// host-side keys are `OAuth2ClientSecret`, `OAuth2AccessToken`,
/// `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID`. The returned material is
/// validated before it can be placed on the wire.
pub(crate) fn oauth2_material(
    explicit: &ConnectionString,
    provider: &OAuth2Provider,
    allow_interactive: bool,
    cancel: Option<&ConnectCancel>,
    seams: &Seams,
) -> Result<(AuthMaterial, Option<CacheKey>, RefreshContext), AuthError> {
    let config = OAuth2Config::from_provider(provider, explicit)?;
    let uid = explicit.get("UID").filter(|uid| !uid.is_empty());

    let transport = seams.transport(&config.http_policy);
    let launcher = seams.browser_launcher();
    let consent: Box<dyn InteractiveConsent> =
        Box::new(crate::oauth::interactive::LoopbackConsent::new(
            config.redirect_uri.clone(),
            config.interactive_timeout,
            &*launcher,
            cancel,
        ));
    let presenter = seams.device_code_presenter();
    let clock = seams.device_code_clock();
    let device_seams = DeviceFlowSeams {
        presenter: &*presenter,
        clock: clock.as_deref(),
        browser: &*launcher,
    };
    let discovery_clock = || seams.discovery_now();
    let acquisition = acquire_oauth2(
        &config,
        &*transport,
        TokenCache::global(),
        seams.unix_now(),
        uid,
        allow_interactive,
        &AcquisitionSeams {
            interactive: Some(&*consent),
            device: Some(device_seams),
            cancel,
            discovery_clock: &discovery_clock,
        },
    )?;
    let TokenAcquisition {
        auth,
        cache_key,
        config,
        token_endpoint,
        refresh_token,
    } = acquisition;
    let (access_token, issuer) = match &auth {
        ResolvedAuth::OAuth2 {
            access_token,
            issuer,
            ..
        } => (access_token.clone(), issuer.clone()),
        _ => unreachable!("acquire_oauth2 always returns OAuth2 material"),
    };
    let context = RefreshContext::new(
        config,
        token_endpoint,
        cache_key,
        access_token,
        refresh_token,
        issuer,
        seams.clone(),
    );
    let material = auth.into_material();
    validate_material(&material)?;
    Ok((material, cache_key, context))
}
#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;

    use std::time::Duration;

    use flex_odbc_proto::{OAuth2ClientAuth, OAuth2Flow};

    use crate::oauth::ConsentGrant;
    use crate::oauth::config::{ClientAuth, TokenResponseFields};
    use crate::oauth::http::{FormRequest, HttpError, HttpResponse};
    use zeroize::Zeroizing;

    #[test]
    fn oauth2_secrets_never_appear_in_diagnostics_trace_debug_or_recorded_http_bodies() {
        const ACCESS: &str = "access-sentinel";
        const REFRESH: &str = "refresh-sentinel";
        const CLIENT: &str = "client-secret-sentinel";
        let secrets = [ACCESS, REFRESH, CLIENT];

        // The parsed configuration's `Debug` keeps every secret behind
        // `Secret(***)`.
        let provider = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            default_client_id: "c".to_owned(),
            token_endpoint: "https://token.example/token".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &cs(&format!(
                "OAuth2ClientSecret={CLIENT};OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH}"
            )),
        )
        .expect("configuration");
        let rendered = format!("{config:?}");
        for secret in secrets {
            assert!(
                !rendered.contains(secret),
                "Debug leaked {secret}: {rendered}"
            );
        }

        // A host configuration diagnostic names the key, never a value.
        let error = OAuth2Config::from_provider(
            &OAuth2Provider {
                discovery_url: "http://issuer/config".to_owned(),
                ..Default::default()
            },
            &cs(&format!(
                "OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH};OAuth2ClientSecret={CLIENT}"
            )),
        )
        .expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");
        for secret in secrets {
            assert!(!error.message.contains(secret), "{}", error.message);
        }

        // A recorded token request stores a secret field's name, never its
        // value, so no recorded body carries a supplied secret.
        let config = OAuth2Config::from_provider(
            &OAuth2Provider {
                token_endpoint: "https://token.example/token".to_owned(),
                default_client_id: "c".to_owned(),
                client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
                ..Default::default()
            },
            &cs(&format!(
                "OAuth2RefreshToken={REFRESH};OAuth2ClientSecret={CLIENT}"
            )),
        )
        .expect("refresh configuration");
        let transport = crate::oauth::http::ScriptedTransport::new();
        acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            false,
            &AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        )
        .expect("refresh token acquired");
        let recorded = format!("{:?}", transport.requests());
        for secret in [REFRESH, CLIENT, ACCESS] {
            assert!(
                !recorded.contains(secret),
                "a recorded request leaked {secret}: {recorded}"
            );
        }
    }

    struct CapturingTransport {
        response: HttpResponse,
        request: Mutex<Option<FormRequest>>,
    }

    impl CapturingTransport {
        fn token_response() -> Self {
            Self {
                response: HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: Zeroizing::new(
                        br#"{"access_token":"access","token_type":"Bearer"}"#.to_vec(),
                    ),
                },
                request: Mutex::new(None),
            }
        }

        fn sent(&self) -> FormRequest {
            self.request
                .lock_recover()
                .clone()
                .expect("a token request was sent")
        }
    }

    impl HttpTransport for CapturingTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("an authorization-code exchange must not GET");
        }

        fn post_form(
            &self,
            request: &mut FormRequest,
            _: Duration,
        ) -> Result<HttpResponse, HttpError> {
            *self.request.lock_recover() = Some(FormRequest {
                url: request.url.clone(),
                fields: request.fields.clone(),
                basic_authorization: request.basic_authorization.clone(),
            });
            Ok(self.response.clone())
        }
    }

    struct FakeConsent {
        code: Secret<String>,
        redirect_uri: String,
        observed: Mutex<Option<(String, String, String)>>,
    }

    impl FakeConsent {
        fn new(code: &str, redirect_uri: &str) -> Self {
            Self {
                code: Secret::new(code.to_owned()),
                redirect_uri: redirect_uri.to_owned(),
                observed: Mutex::new(None),
            }
        }
    }

    impl InteractiveConsent for FakeConsent {
        fn authorize(
            &self,
            authorization_url: &str,
            state: &str,
            verifier: &CodeVerifier,
        ) -> Result<ConsentGrant, AuthError> {
            *self.observed.lock_recover() = Some((
                authorization_url.to_owned(),
                state.to_owned(),
                verifier.expose().to_owned(),
            ));
            Ok(ConsentGrant {
                code: self.code.clone(),
                redirect_uri: self.redirect_uri.clone(),
            })
        }
    }

    fn authorization_config(redirect_uri: &str) -> OAuth2Config {
        OAuth2Config {
            flow: Flow::AuthorizationCode,
            client_id: Some("client".to_owned()),
            client_secret: None,
            client_auth: ClientAuth::Basic,
            issuer: None,
            discovery_url: None,
            authorization_endpoint: Some("https://issuer.example/authorize".to_owned()),
            token_endpoint: Some("https://issuer.example/token".to_owned()),
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: redirect_uri.to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        }
    }

    #[test]
    fn authorization_code_discovery_without_an_authorization_endpoint_is_hy000() {
        let config = OAuth2Config {
            flow: Flow::AuthorizationCode,
            client_id: Some("client".to_owned()),
            client_secret: None,
            client_auth: ClientAuth::Basic,
            issuer: Some("https://issuer-no-authz.example".to_owned()),
            discovery_url: None,
            authorization_endpoint: None,
            token_endpoint: None,
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: "http://127.0.0.1:0/callback".to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        };
        let transport = DiscoveryTransport::new(
            br#"{"issuer":"https://issuer-no-authz.example","token_endpoint":"https://issuer-no-authz.example/token"}"#,
        );
        let error = resolve_endpoints(&config, &transport, &|| Duration::ZERO, &|| false)
            .expect_err("discovery has no authorization endpoint");
        assert_eq!(error.sql_state, "HY000");
        assert!(
            error.message.contains("authorization_endpoint"),
            "{}",
            error.message
        );
    }

    #[test]
    fn authorization_code_exchange_uses_the_consent_redirect_uri() {
        let configured_redirect = "http://127.0.0.1:0/callback";
        let bound_redirect = "http://127.0.0.1:45123/callback";
        let config = authorization_config(configured_redirect);
        let transport = CapturingTransport::token_response();
        let consent = FakeConsent::new("grant-code", bound_redirect);

        let resolved = acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            true,
            &AcquisitionSeams {
                interactive: Some(&consent),
                device: None,
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        )
        .expect("token acquired");

        match resolved.auth {
            ResolvedAuth::OAuth2 { access_token, .. } => {
                assert_eq!(access_token.expose().as_str(), "access");
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }

        let (authorization_url, state, verifier) = consent
            .observed
            .lock_recover()
            .clone()
            .expect("consent observed");
        assert!(
            authorization_url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A0%2Fcallback"),
            "{authorization_url}"
        );
        assert!(!state.is_empty());

        let sent = transport.sent();
        let field = |name: &str| {
            sent.fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(field("grant_type"), Some("authorization_code"));
        assert_eq!(field("code"), Some("grant-code"));
        assert_eq!(field("redirect_uri"), Some(bound_redirect));
        assert_eq!(field("code_verifier"), Some(verifier.as_str()));
        assert_eq!(field("client_id"), Some("client"));
    }

    // ---- ARC007: the host-side acquisition cancellation window ----

    fn refresh_window_context(unique: &str, timeout_ms: u64) -> RefreshContext {
        let text =
            format!("OAuth2AccessToken=rejected-{unique};OAuth2RefreshToken=refresh-{unique}");
        let provider = OAuth2Provider {
            default_client_id: format!("client-{unique}"),
            token_endpoint: format!("https://token-{unique}.invalid/token"),
            http_timeout_ms: timeout_ms,
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse(&text).expect("connection string"),
        )
        .expect("config");
        RefreshContext::new(
            config,
            Some(format!("https://token-{unique}.invalid/token")),
            None,
            Secret::new(format!("rejected-{unique}")),
            Some(Secret::new(format!("refresh-{unique}"))),
            String::new(),
            Seams::capture(),
        )
    }

    struct ScriptedGuard;

    impl Drop for ScriptedGuard {
        fn drop(&mut self) {
            let _ = take_scripted_transport();
        }
    }

    #[test]
    fn the_host_side_acquisition_carries_the_connection_cancel_window() {
        let _ = take_scripted_transport();
        let _guard = ScriptedGuard;
        let transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
        let context = refresh_window_context("window", 5000);
        let window = context.begin_host_work();

        let started = std::time::Instant::now();
        let result = std::thread::scope(|scope| {
            let exchange = scope.spawn(|| refresh_oauth2(&context));
            // Wait until the stalled POST is on the wire, then signal the same
            // window a DBC cancel signals.
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while transport.token_requests().is_empty() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the stalled token POST never reached the transport"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                context.signal_host_work(),
                "the acquisition window is open before the POST"
            );
            exchange.join().expect("the exchange thread finishes")
        });
        let error = result.err().expect("a signaled window aborts the exchange");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the window aborts the POST without waiting for the 5 s deadline"
        );
        assert_eq!(
            transport.token_requests().len(),
            1,
            "the POST was attempted"
        );
        assert_eq!(
            transport.token_requests()[0].timeout,
            Duration::from_secs(5),
            "the exchange carries the one configured whole-exchange deadline"
        );
        drop(window);
    }

    #[test]
    fn cancel_before_the_token_post_skips_the_exchange_and_returns_hy008() {
        let _ = take_scripted_transport();
        let _guard = ScriptedGuard;
        let transport = install_scripted_transport(ScriptedTransport::new());
        let context = refresh_window_context("before", 5000);
        let window = context.begin_host_work();
        assert!(context.signal_host_work(), "the window is open");

        let error = refresh_oauth2(&context)
            .err()
            .expect("a cancel before the POST skips the exchange");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            transport.token_requests().is_empty(),
            "no token POST is written"
        );
        drop(window);
    }

    #[test]
    fn retry_policy_maps_refresh_failures_to_sqlstates() {
        use RefreshFailure::{
            AcquisitionFailure, AcquisitionTimeout, Cancelled, Malformed, Rejected, Transport,
        };

        assert_eq!(
            RetryPolicy::sql_state(AcquisitionTimeout, ""),
            "HY008",
            "a missed acquisition window is the cancel state"
        );
        assert_eq!(
            RetryPolicy::sql_state(AcquisitionFailure, ""),
            "28000",
            "a failed acquisition keeps the authorization state"
        );
        assert_eq!(
            RetryPolicy::sql_state(Rejected, ""),
            "HY000",
            "an empty server state defaults to the general error"
        );
        assert_eq!(
            RetryPolicy::sql_state(Rejected, "08003"),
            "08003",
            "a non-empty server state is surfaced verbatim"
        );
        assert_eq!(
            RetryPolicy::sql_state(Malformed, ""),
            "HY000",
            "a malformed refresh reply is a general error"
        );
        assert_eq!(
            RetryPolicy::sql_state(Transport, ""),
            "08S01",
            "a transport failure on the refresh or retry keeps the connection state"
        );
        assert_eq!(
            RetryPolicy::sql_state(Cancelled, ""),
            "HY008",
            "a cancel that wins the retry is the cancel state"
        );
    }

    struct GateRelease(Option<std::sync::mpsc::Sender<()>>);

    impl GateRelease {
        fn new() -> (Self, std::sync::mpsc::Receiver<()>) {
            let (sender, receiver) = std::sync::mpsc::channel();
            (Self(Some(sender)), receiver)
        }

        fn release(&mut self) {
            if let Some(sender) = self.0.take() {
                sender.send(()).unwrap_or(());
            }
        }
    }

    impl Drop for GateRelease {
        fn drop(&mut self) {
            self.release();
        }
    }

    struct GatedTokenTransport {
        response_body: String,
        entered: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl HttpTransport for GatedTokenTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("an explicit token endpoint must not GET");
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            if let Some(entered) = self.entered.lock_recover().take() {
                entered.send(()).unwrap_or(());
            }
            self.release
                .lock_recover()
                .recv()
                .expect("the token gate opens");
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(self.response_body.as_bytes().to_vec()),
            })
        }
    }

    fn client_credentials_config(unique: &str) -> OAuth2Config {
        OAuth2Config {
            flow: Flow::ClientCredentials,
            client_id: Some(format!("client-{unique}")),
            client_secret: None,
            client_auth: ClientAuth::Basic,
            issuer: None,
            discovery_url: None,
            authorization_endpoint: None,
            token_endpoint: Some(format!("https://token-{unique}.invalid/token")),
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: String::new(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        }
    }

    #[test]
    fn acquire_oauth2_waiter_cancel_returns_hy008_while_the_leader_exchanges() {
        let config = client_credentials_config("flight-acquire");
        let cache = std::sync::Arc::new(TokenCache::new());
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (mut release, release_rx) = GateRelease::new();
        let transport = std::sync::Arc::new(GatedTokenTransport {
            response_body:
                r#"{"access_token":"leader-access","token_type":"Bearer","expires_in":3600}"#
                    .to_owned(),
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(release_rx),
        });
        let leader = {
            let config = config.clone();
            let cache = std::sync::Arc::clone(&cache);
            let transport = std::sync::Arc::clone(&transport);
            std::thread::spawn(move || {
                let clock = || Duration::ZERO;
                let seams = AcquisitionSeams {
                    interactive: None,
                    device: None,
                    cancel: None,
                    discovery_clock: &clock,
                };
                acquire_oauth2(&config, &*transport, &cache, 0, None, false, &seams)
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the leader reached the token exchange");

        let cancel_b = std::sync::Arc::new(ConnectCancel::new());
        assert!(cancel_b.begin(), "the waiter's connect window is open");
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let waiter = {
            let cache = std::sync::Arc::clone(&cache);
            let transport = std::sync::Arc::clone(&transport);
            let waiter_cancel = std::sync::Arc::clone(&cancel_b);
            std::thread::spawn(move || {
                let clock = || Duration::ZERO;
                let seams = AcquisitionSeams {
                    interactive: None,
                    device: None,
                    cancel: Some(waiter_cancel.as_ref()),
                    discovery_clock: &clock,
                };
                let result = acquire_oauth2(&config, &*transport, &cache, 0, None, false, &seams);
                drop(result_tx.send(result));
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            matches!(
                result_rx.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "the waiter is blocked on the leader's token flight"
        );

        let cancelled_at = std::time::Instant::now();
        assert!(
            cancel_b.signal(),
            "the waiter's connect window is signalled"
        );
        let waiter_result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the cancelled waiter returns promptly");
        let error = waiter_result
            .err()
            .expect("a cancelled waiter returns HY008");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(2),
            "the waiter observes its connect cancel while the leader waits"
        );

        release.release();
        let leader_result = leader
            .join()
            .expect("leader thread")
            .expect("the leader still completes");
        match leader_result.auth {
            ResolvedAuth::OAuth2 { access_token, .. } => {
                assert_eq!(access_token.expose(), "leader-access");
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }
        waiter.join().expect("waiter thread");
    }

    #[test]
    fn refresh_oauth2_waiter_cancel_returns_hy008_while_the_leader_refreshes() {
        let _ = take_scripted_transport();
        let _guard = ScriptedGuard;
        let _transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::InvalidGrant));
        let unique = "flight-refresh";
        let key = CacheKey::new(
            &format!("https://token-{unique}.invalid/token"),
            &format!("client-{unique}"),
            "",
            Flow::ClientCredentials,
            None,
            None,
        );
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (mut release, release_rx) = GateRelease::new();
        let leader = {
            let fallback = Secret::new(format!("refresh-{unique}"));
            let rejected = format!("rejected-{unique}");
            std::thread::spawn(move || {
                TokenCache::global().refresh_rejected(
                    &|| false,
                    &key,
                    100,
                    &rejected,
                    Some(fallback.expose().as_str()),
                    |refresh_token| {
                        assert_eq!(refresh_token, fallback.expose().as_str());
                        entered_tx.send(()).expect("leader signals entry");
                        release_rx.recv().expect("leader gate opens");
                        Ok(token::AccessToken {
                            access_token: Secret::new("leader-new".to_owned()),
                            token_type: "Bearer".to_owned(),
                            expires_in: Some(3600),
                            expiry_mode: ExpiryMode::RelativeSeconds,
                            refresh_token: Some(Secret::new("leader-refresh".to_owned())),
                            scope: None,
                        })
                    },
                )
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the leader reached the refresh grant");

        let provider = OAuth2Provider {
            default_client_id: format!("client-{unique}"),
            token_endpoint: format!("https://token-{unique}.invalid/token"),
            http_timeout_ms: 5000,
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse(&format!(
                "OAuth2AccessToken=rejected-{unique};OAuth2RefreshToken=refresh-{unique}"
            ))
            .expect("connection string"),
        )
        .expect("config");
        let context = std::sync::Arc::new(RefreshContext::new(
            config,
            Some(format!("https://token-{unique}.invalid/token")),
            Some(key),
            Secret::new(format!("rejected-{unique}")),
            Some(Secret::new(format!("refresh-{unique}"))),
            String::new(),
            Seams::capture(),
        ));
        let window = context.begin_host_work();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let waiter = {
            let context = std::sync::Arc::clone(&context);
            std::thread::spawn(move || {
                let result = refresh_oauth2(&context);
                drop(result_tx.send(result));
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            matches!(
                result_rx.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "the waiter is blocked on the leader's refresh flight"
        );

        let cancelled_at = std::time::Instant::now();
        assert!(context.signal_host_work(), "the host work window is open");
        let waiter_result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the cancelled waiter returns promptly");
        let error = waiter_result
            .err()
            .expect("a cancelled waiter returns HY008");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(2),
            "the waiter observes its host-work cancel while the leader refreshes"
        );

        release.release();
        let leader_entry = leader
            .join()
            .expect("leader thread")
            .expect("the leader still completes its refresh");
        assert_eq!(leader_entry.access_token.expose(), "leader-new");
        waiter.join().expect("waiter thread");
        drop(window);
        TokenCache::global().evict(&key);
    }
}
