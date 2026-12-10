//! Data-source authentication: inference, secret sources, wire material, and
//! the pre-connect auth-config exchange (ADR 0009 decisions 1-4 and 9).
//!
//! The family is inferred from the completed connection string; the host then
//! resolves the family's secret source, builds one [`AuthMaterial`], and sends
//! it on `connect` only when the sidecar advertised `supports_auth_material`.
//! Secret values live behind [`Secret`] until the proto message is built, and
//! diagnostics name the key or source, never the value.

use std::path::{Path, PathBuf};

use flex_odbc_proto::{
    AnonymousAuth, ApiKeyAuth, ApiKeyLocation, AuthConfigRequest, AuthConfigResponse, AuthMaterial,
    AuthMethod, BasicAuth, BearerAuth, OAuth2Auth, OAuth2Provider, UidOnlyAuth, auth_material,
};

use crate::oauth::browser::BrowserLauncher;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::oauth::config::{Flow, OAuth2Config};
use crate::oauth::device::{DeviceCodeClock, DeviceCodePresenter};
use crate::oauth::http::HttpTransport;
use crate::oauth::pkce::{self, CodeVerifier};
use crate::oauth::{ConnectCancel, InteractiveConsent, device, discovery, token};
use crate::secret::Secret;
use crate::setup::dsn::{ConnectionString, quote_value};

// The OAuth2 engine stays crate-private; the scripted browser, OIDC transport,
// and device-code seams are re-exported so the SDK conformance tier can drive
// interactive consent, token acquisition, and the device grant without a real
// network, browser, message box, or clock.
pub use crate::oauth::browser::{
    LaunchRecord, ScriptedBrowser, install_scripted_browser, take_scripted_browser,
};
pub use crate::oauth::device::{
    DeviceCodePrompt, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter,
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    take_scripted_device_code_clock, take_scripted_device_code_presenter,
};
pub use crate::oauth::http::{
    DeviceAuthorizationMode, DiscoveryMode, RecordedHttpRequest, ScriptedTransport, TokenMode,
    install_scripted_transport, take_scripted_transport,
};

/// A host auth configuration defect (ADR 0009 decision 8).
pub const STATE_CONFIG: &str = "IM001";
/// A malformed auth-config reply or auth material (ADR 0009 decision 8).
pub const STATE_PROTOCOL: &str = "HY000";
/// A data-source connection-establishment failure (ADR 0009 decision 8).
pub const STATE_CONNECTION: &str = "08001";
/// An invalid authorization specification (ADR 0009 decision 8).
pub const STATE_AUTHORIZATION: &str = "28000";
/// The interactive consent wait expired or was cancelled (ADR 0009 decision 7).
pub const STATE_TIMEOUT: &str = "HY008";

/// A host-side auth failure with the SQLSTATE the connect entrypoint posts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthError {
    pub sql_state: &'static str,
    pub message: String,
    invalid_grant: bool,
}

impl AuthError {
    pub fn config(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONFIG,
            message: message.into(),
            invalid_grant: false,
        }
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_PROTOCOL,
            message: message.into(),
            invalid_grant: false,
        }
    }

    /// A token or discovery endpoint could not be reached (network or TLS).
    pub fn connection(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONNECTION,
            message: message.into(),
            invalid_grant: false,
        }
    }

    /// A credential the authorization server or data source rejected.
    pub fn authorization(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: false,
        }
    }

    /// An OAuth `invalid_grant` response, which permits a fresh-flow fallback.
    pub fn invalid_grant(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: true,
        }
    }

    /// The interactive consent wait expired or was cancelled.
    pub fn timeout(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_TIMEOUT,
            message: message.into(),
            invalid_grant: false,
        }
    }

    /// Whether the authorization server answered `invalid_grant`.
    pub fn is_invalid_grant(&self) -> bool {
        self.invalid_grant
    }
}

/// The credential family inferred from the connection string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    OAuth2,
    ApiKey,
    Bearer,
    Basic,
    UidOnly,
    Anonymous,
}

impl Family {
    /// Whether the family needs a secret the legacy connection-string path
    /// cannot deliver without `supports_auth_material`.
    pub fn requires_auth_material(self) -> bool {
        matches!(self, Self::OAuth2 | Self::ApiKey | Self::Bearer)
    }

    pub fn method(self) -> AuthMethod {
        match self {
            Self::OAuth2 => AuthMethod::Oauth2,
            Self::ApiKey => AuthMethod::ApiKey,
            Self::Bearer => AuthMethod::Bearer,
            Self::Basic => AuthMethod::Basic,
            Self::UidOnly => AuthMethod::UidOnly,
            Self::Anonymous => AuthMethod::Anonymous,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OAuth2 => "oauth2",
            Self::ApiKey => "api_key",
            Self::Bearer => "bearer",
            Self::Basic => "basic",
            Self::UidOnly => "uid_only",
            Self::Anonymous => "anonymous",
        }
    }
}

/// The hello capability bits that gate structured authentication.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AuthCapabilities {
    pub supports_auth_material: bool,
    pub supports_auth_config: bool,
}

impl AuthCapabilities {
    /// The full structured path: `auth_config`, then `auth`.
    pub fn sends_auth_config(self) -> bool {
        self.supports_auth_material && self.supports_auth_config
    }

    /// `ConnectRequest.auth` is gated by the material bit alone.
    pub fn sends_connect_auth(self) -> bool {
        self.supports_auth_material
    }
}

/// The selected family after the auth-config exchange.
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    /// Use this family. For the anonymous candidate this is the host's own
    /// inference; for an explicit family the sidecar's answer never switches it.
    Family(Family),
    /// The sidecar requires OAuth2 and supplied provider metadata. The host
    /// merges the provider defaults, acquires one token with the OAuth2 engine,
    /// and sends it as `Connect.auth`.
    OAuth2Acquire(OAuth2Provider),
}

/// The host's resolved material, before it becomes the proto message.
///
/// `Debug` is safe: every secret is a [`Secret`] and prints `Secret(***)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedAuth {
    Anonymous,
    Basic {
        user: String,
        password: Secret<String>,
    },
    UidOnly {
        user: String,
    },
    Bearer {
        token: Secret<String>,
    },
    ApiKey {
        name: String,
        value: Secret<String>,
        location: ApiKeyLocation,
    },
    OAuth2 {
        access_token: Secret<String>,
        token_type: String,
        expires_at_unix_seconds: i64,
        scope: String,
        issuer: String,
    },
}

impl ResolvedAuth {
    /// Consume the resolved material into its wire message. The [`Secret`]
    /// values are dropped (and zeroized) once copied.
    pub fn into_material(self) -> AuthMaterial {
        let kind = match self {
            Self::Anonymous => auth_material::Kind::Anonymous(AnonymousAuth {}),
            Self::Basic { user, password } => auth_material::Kind::Basic(BasicAuth {
                user,
                password: password.expose().clone(),
            }),
            Self::UidOnly { user } => auth_material::Kind::UidOnly(UidOnlyAuth { user }),
            Self::Bearer { token } => auth_material::Kind::Bearer(BearerAuth {
                token: token.expose().clone(),
            }),
            Self::ApiKey {
                name,
                value,
                location,
            } => auth_material::Kind::ApiKey(ApiKeyAuth {
                name,
                value: value.expose().clone(),
                location: location as i32,
            }),
            Self::OAuth2 {
                access_token,
                token_type,
                expires_at_unix_seconds,
                scope,
                issuer,
            } => auth_material::Kind::Oauth2(OAuth2Auth {
                access_token: access_token.expose().clone(),
                token_type,
                expires_at_unix_seconds,
                scope,
                issuer,
            }),
        };
        AuthMaterial { kind: Some(kind) }
    }
}

/// Infer the credential family from a completed connection string.
///
/// Keys are ASCII case-insensitive and the parser keeps the first occurrence.
/// Empty values count as absent for the token-source keys but not for
/// `UID`/`PWD`.
pub fn infer_family(connection_string: &ConnectionString) -> Result<Family, AuthError> {
    if has_non_empty_oauth2_key(connection_string) {
        return Ok(Family::OAuth2);
    }
    // The API-key family's value sources are token sources (an empty value is
    // absent), while its name and location are ordinary configuration keys
    // (presence selects the family).
    if ["ApiKey", "ApiKeyFile", "ApiKeyEnv"]
        .iter()
        .any(|key| has_non_empty(connection_string, key))
        || connection_string.get("ApiKeyName").is_some()
        || connection_string.get("ApiKeyLocation").is_some()
    {
        return Ok(Family::ApiKey);
    }
    if ["BearerToken", "BearerTokenFile", "BearerTokenEnv"]
        .iter()
        .any(|key| has_non_empty(connection_string, key))
    {
        return Ok(Family::Bearer);
    }

    let uid = connection_string.get("UID").is_some();
    let pwd = connection_string.get("PWD").is_some();
    match (uid, pwd) {
        (true, true) => Ok(Family::Basic),
        (true, false) => Ok(Family::UidOnly),
        (false, true) => Err(AuthError::config(
            "PWD was supplied without UID; both are required for Basic authentication",
        )),
        (false, false) => Ok(Family::Anonymous),
    }
}

fn has_non_empty(connection_string: &ConnectionString, key: &str) -> bool {
    connection_string
        .get(key)
        .is_some_and(|value| !value.is_empty())
}

fn has_non_empty_oauth2_key(connection_string: &ConnectionString) -> bool {
    connection_string.iter().any(|(key, value)| {
        if !key.to_ascii_lowercase().starts_with("oauth2") {
            return false;
        }
        // The access/refresh token sources count as absent when empty; every
        // other OAuth2 key selects the family by presence.
        if is_oauth2_token_source(key) {
            !value.is_empty()
        } else {
            true
        }
    })
}

fn is_oauth2_token_source(key: &str) -> bool {
    [
        "OAuth2AccessToken",
        "OAuth2AccessTokenFile",
        "OAuth2AccessTokenEnv",
        "OAuth2RefreshToken",
        "OAuth2RefreshTokenFile",
        "OAuth2RefreshTokenEnv",
    ]
    .iter()
    .any(|source| key.eq_ignore_ascii_case(source))
}

/// Build and validate the material for `family`.
pub fn build_material(
    family: Family,
    connection_string: &ConnectionString,
    config_base: Option<&Path>,
) -> Result<ResolvedAuth, AuthError> {
    let resolved = match family {
        Family::Anonymous => ResolvedAuth::Anonymous,
        Family::Basic => ResolvedAuth::Basic {
            user: connection_string.get("UID").unwrap_or_default().to_owned(),
            password: Secret::new(connection_string.get("PWD").unwrap_or_default().to_owned()),
        },
        Family::UidOnly => ResolvedAuth::UidOnly {
            user: connection_string.get("UID").unwrap_or_default().to_owned(),
        },
        Family::Bearer => {
            let token = resolve_token_source(
                connection_string,
                config_base,
                "BearerToken",
                "BearerTokenFile",
                "BearerTokenEnv",
            )?
            .ok_or_else(|| {
                AuthError::config(
                    "the bearer family requires BearerToken, BearerTokenFile, or BearerTokenEnv",
                )
            })?;
            ResolvedAuth::Bearer { token }
        }
        Family::ApiKey => {
            let value = resolve_token_source(
                connection_string,
                config_base,
                "ApiKey",
                "ApiKeyFile",
                "ApiKeyEnv",
            )?
            .ok_or_else(|| {
                AuthError::config("the API-key family requires ApiKey, ApiKeyFile, or ApiKeyEnv")
            })?;
            let name = connection_string
                .get("ApiKeyName")
                .filter(|value| !value.is_empty())
                .ok_or_else(|| AuthError::config("the API-key family requires the ApiKeyName key"))?
                .to_owned();
            let location = match connection_string.get("ApiKeyLocation") {
                None => ApiKeyLocation::Header,
                Some(value) if value.eq_ignore_ascii_case("header") => ApiKeyLocation::Header,
                Some(value) if value.eq_ignore_ascii_case("query") => ApiKeyLocation::Query,
                Some(value) => {
                    return Err(AuthError::config(format!(
                        "ApiKeyLocation '{value}' is invalid; expected 'header' or 'query'"
                    )));
                }
            };
            ResolvedAuth::ApiKey {
                name,
                value,
                location,
            }
        }
        Family::OAuth2 => {
            let access_token = resolve_token_source(
                connection_string,
                config_base,
                "OAuth2AccessToken",
                "OAuth2AccessTokenFile",
                "OAuth2AccessTokenEnv",
            )?
            .ok_or_else(|| {
                AuthError::config(
                    "the OAuth2 family requires OAuth2AccessToken, OAuth2AccessTokenFile, or OAuth2AccessTokenEnv",
                )
            })?;
            ResolvedAuth::OAuth2 {
                access_token,
                token_type: "Bearer".to_owned(),
                // A pre-acquired token's expiry is unknown (ADR 0009 §5).
                expires_at_unix_seconds: 0,
                scope: connection_string
                    .get("OAuth2Scope")
                    .unwrap_or_default()
                    .to_owned(),
                issuer: connection_string
                    .get("OAuth2Issuer")
                    .unwrap_or_default()
                    .to_owned(),
            }
        }
    };
    Ok(resolved)
}

/// Build, convert, and validate one wire material.
pub fn build_validated_material(
    family: Family,
    connection_string: &ConnectionString,
    config_base: Option<&Path>,
) -> Result<AuthMaterial, AuthError> {
    let material = build_material(family, connection_string, config_base)?.into_material();
    validate_material(&material)?;
    Ok(material)
}

/// Resolve the highest-precedence non-empty source for one token prefix.
///
/// The file source reads the first line and trims ASCII whitespace; a relative
/// path resolves against `config_base`, never the process CWD. A selected
/// source that cannot yield a value is `IM001`; lower sources are not tried.
pub(crate) fn resolve_token_source(
    connection_string: &ConnectionString,
    config_base: Option<&Path>,
    literal_key: &str,
    file_key: &str,
    env_key: &str,
) -> Result<Option<Secret<String>>, AuthError> {
    if let Some(value) = connection_string
        .get(file_key)
        .filter(|value| !value.is_empty())
    {
        let path = resolve_secret_path(config_base, value).ok_or_else(|| {
            AuthError::config(format!(
                "{file_key} names the relative path '{value}' but no configuration directory is available"
            ))
        })?;
        let text = std::fs::read_to_string(&path).map_err(|source| {
            AuthError::config(format!(
                "{file_key} could not read {}: {source}",
                path.display()
            ))
        })?;
        let secret = text
            .lines()
            .next()
            .unwrap_or_default()
            .trim_matches(|character: char| character.is_ascii_whitespace())
            .to_owned();
        if secret.is_empty() {
            return Err(AuthError::config(format!(
                "{file_key} names an empty file: {}",
                path.display()
            )));
        }
        return Ok(Some(Secret::new(secret)));
    }

    if let Some(name) = connection_string
        .get(env_key)
        .filter(|value| !value.is_empty())
    {
        return match std::env::var(name) {
            Ok(value) if !value.is_empty() => Ok(Some(Secret::new(value))),
            _ => Err(AuthError::config(format!(
                "{env_key} names an unset or empty environment variable '{name}'"
            ))),
        };
    }

    Ok(connection_string
        .get(literal_key)
        .filter(|value| !value.is_empty())
        .map(|value| Secret::new(value.to_owned())))
}

fn resolve_secret_path(config_base: Option<&Path>, value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    if path.is_absolute() {
        return Some(path.to_owned());
    }
    config_base.map(|base| base.join(path))
}

/// Validate the wire shape: exactly one kind, non-empty required fields, and a
/// `Bearer` OAuth2 token type (case-insensitive).
pub fn validate_material(material: &AuthMaterial) -> Result<(), AuthError> {
    let Some(kind) = &material.kind else {
        return Err(AuthError::protocol("auth material carries no kind"));
    };
    match kind {
        auth_material::Kind::Anonymous(_) => Ok(()),
        auth_material::Kind::Basic(basic) => require(&basic.user, "Basic.user"),
        auth_material::Kind::UidOnly(uid_only) => require(&uid_only.user, "UidOnly.user"),
        auth_material::Kind::Bearer(bearer) => require(&bearer.token, "Bearer.token"),
        auth_material::Kind::ApiKey(api_key) => {
            require(&api_key.name, "ApiKey.name")?;
            require(&api_key.value, "ApiKey.value")?;
            ApiKeyLocation::try_from(api_key.location).map_err(|_| {
                AuthError::protocol("auth material carried an unknown ApiKeyLocation")
            })?;
            Ok(())
        }
        auth_material::Kind::Oauth2(oauth2) => {
            require(&oauth2.access_token, "OAuth2.access_token")?;
            require(&oauth2.token_type, "OAuth2.token_type")?;
            if !oauth2.token_type.eq_ignore_ascii_case("Bearer") {
                return Err(AuthError::protocol(
                    "OAuth2.token_type must be Bearer (case-insensitive)",
                ));
            }
            Ok(())
        }
    }
}

fn require(value: &str, field: &str) -> Result<(), AuthError> {
    if value.is_empty() {
        return Err(AuthError::protocol(format!(
            "auth material field {field} is empty"
        )));
    }
    Ok(())
}

/// The pre-connect auth-config request: connection id and the raw string only.
pub fn auth_config_request(connection_id: u64, connection_string: &str) -> AuthConfigRequest {
    AuthConfigRequest {
        connection_id,
        connection_string: connection_string.to_owned(),
    }
}

/// Merge the sidecar's answer with the host's inference (ADR 0009 decision 4).
///
/// An empty `methods` list means no auth configuration. An explicit family is
/// never switched; the sidecar validates it on `connect`. With no application
/// family key, `required` selects the family: only `ANONYMOUS` and `OAUTH2`
/// (with provider metadata) are satisfiable.
pub fn merge_selection(
    inferred: Family,
    reply: &AuthConfigResponse,
) -> Result<Selection, AuthError> {
    let required = AuthMethod::try_from(reply.required).map_err(|_| {
        AuthError::protocol("AuthConfigResponse carried an unknown required method")
    })?;
    for method in &reply.methods {
        AuthMethod::try_from(*method).map_err(|_| {
            AuthError::protocol("AuthConfigResponse carried an unknown auth method")
        })?;
    }

    if reply.methods.is_empty() {
        return Ok(Selection::Family(inferred));
    }
    if inferred != Family::Anonymous {
        return Ok(Selection::Family(inferred));
    }

    match required {
        AuthMethod::Unspecified | AuthMethod::Anonymous => Ok(Selection::Family(Family::Anonymous)),
        AuthMethod::Oauth2 => {
            let provider = reply.oauth2.clone().ok_or_else(|| {
                AuthError::config("the sidecar requires OAuth2 but supplied no provider metadata")
            })?;
            if provider.issuer.is_empty()
                && provider.authorization_endpoint.is_empty()
                && provider.token_endpoint.is_empty()
            {
                return Err(AuthError::config(
                    "the sidecar requires OAuth2 but supplied no provider endpoint",
                ));
            }
            Ok(Selection::OAuth2Acquire(provider))
        }
        other => Err(AuthError::config(format!(
            "the sidecar requires {} but the application supplied no credential source",
            method_name(other)
        ))),
    }
}

fn method_name(method: AuthMethod) -> &'static str {
    match method {
        AuthMethod::Unspecified => "no family",
        AuthMethod::Anonymous => "anonymous",
        AuthMethod::Basic => "basic",
        AuthMethod::UidOnly => "uid_only",
        AuthMethod::Bearer => "bearer",
        AuthMethod::ApiKey => "api_key",
        AuthMethod::Oauth2 => "oauth2",
    }
}

/// Fill the OAuth2 provider defaults the application left absent. Explicit
/// connection-string values always win.
pub fn merge_provider_defaults(
    explicit: &ConnectionString,
    provider: &OAuth2Provider,
) -> ConnectionString {
    let mut defaults = String::new();
    for (key, value) in [
        ("OAuth2Issuer", provider.issuer.as_str()),
        (
            "OAuth2AuthorizationEndpoint",
            provider.authorization_endpoint.as_str(),
        ),
        ("OAuth2TokenEndpoint", provider.token_endpoint.as_str()),
        ("OAuth2Scope", provider.default_scope.as_str()),
        ("OAuth2ClientId", provider.default_client_id.as_str()),
    ] {
        if !value.is_empty() && explicit.get(key).is_none() {
            defaults.push_str(key);
            defaults.push('=');
            defaults.push_str(&quote_value(value));
            defaults.push(';');
        }
    }
    match ConnectionString::parse(&defaults) {
        Ok(defaults) => explicit.merge(&defaults),
        Err(_) => explicit.clone(),
    }
}

/// The connection string echoed to the application after connect.
///
/// The host never adds a resolved or sidecar-supplied secret to the echo: the
/// completed application string is returned unchanged.
pub fn echo_connection_string(completed: &str) -> &str {
    completed
}

/// The endpoints a flow needs after discovery fills any absent value.
#[derive(Debug)]
struct Endpoints {
    issuer: Option<String>,
    authorization: Option<String>,
    token: String,
    device_authorization: Option<String>,
}

/// Resolve the token endpoint (and the flow's other endpoint), fetching OIDC
/// discovery only when an endpoint is absent.
fn resolve_endpoints(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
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
        }
    } else {
        let Some(issuer) = config.issuer.as_deref() else {
            return Err(AuthError::config(
                "the OAuth2 flow requires an endpoint or an issuer for discovery",
            ));
        };
        let metadata = discovery::discover(issuer, transport, config.http_timeout)?;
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
/// entry to evict when the data source later rejects it.
pub(crate) struct TokenAcquisition {
    pub auth: ResolvedAuth,
    pub cache_key: Option<CacheKey>,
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
    seams: AcquisitionSeams<'_>,
) -> Result<TokenAcquisition, AuthError> {
    // A pre-acquired access token skips discovery and acquisition entirely.
    if let Some(access_token) = &config.access_token {
        return Ok(TokenAcquisition {
            auth: ResolvedAuth::OAuth2 {
                access_token: access_token.clone(),
                token_type: "Bearer".to_owned(),
                expires_at_unix_seconds: 0,
                scope: config.scope.clone().unwrap_or_default(),
                issuer: config.issuer.clone().unwrap_or_default(),
            },
            cache_key: None,
        });
    }

    let endpoints = resolve_endpoints(config, transport)?;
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

    let entry = cache.acquire(
        &key,
        now,
        allow_interactive,
        || {
            if let Some(refresh_token) = &config.refresh_token {
                let request =
                    token::refresh_request(config, &token_endpoint, refresh_token.expose())?;
                return token::exchange(transport, &request, config.http_timeout);
            }
            match config.flow {
                Flow::ClientCredentials => {
                    let request = token::client_credentials_request(config, &token_endpoint)?;
                    token::exchange(transport, &request, config.http_timeout)
                }
                Flow::AuthorizationCode => {
                    let Some(interactive) = seams.interactive else {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 authorization-code flow",
                        ));
                    };
                    if !allow_interactive {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 authorization-code flow",
                        ));
                    }
                    let verifier = CodeVerifier::generate()?;
                    let state = pkce::generate_state()?;
                    let mut endpoint_config = config.clone();
                    endpoint_config.authorization_endpoint = endpoints.authorization.clone();
                    let url = pkce::authorization_url(&endpoint_config, &verifier, &state)?;
                    let grant = interactive.authorize(&url, &state, &verifier)?;
                    let mut exchange_config = config.clone();
                    exchange_config.redirect_uri = grant.redirect_uri;
                    let request = token::authorization_code_request(
                        &exchange_config,
                        &token_endpoint,
                        &grant.code,
                        verifier.expose(),
                    )?;
                    token::exchange(transport, &request, config.http_timeout)
                }
                Flow::DeviceCode => {
                    // The consent check runs before the device authorization
                    // request, so a NOPROMPT connect issues no code.
                    if !allow_interactive {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 device authorization grant",
                        ));
                    }
                    let Some(device_seams) = seams.device.as_ref() else {
                        return Err(AuthError::protocol(
                            "the OAuth2 device-flow seams are unavailable",
                        ));
                    };
                    let device_endpoint = discovery::device_authorization_endpoint(
                        endpoints.device_authorization.as_deref(),
                    )?;
                    device::acquire(
                        config,
                        transport,
                        device_endpoint,
                        &token_endpoint,
                        device::DeviceRunner {
                            presenter: device_seams.presenter,
                            clock: device_seams.clock,
                            browser: device_seams.browser,
                            cancel: seams.cancel,
                        },
                    )
                }
            }
        },
        |refresh_token| {
            let request = token::refresh_request(config, &token_endpoint, refresh_token)?;
            token::exchange(transport, &request, config.http_timeout)
        },
    )?;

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
    })
}

/// Resolve the merged OAuth2 configuration and acquire one access token.
///
/// Explicit connection-string values win; the sidecar provider fills only an
/// absent issuer, client id, scope, or endpoint, and never a secret, refresh
/// token, or access token. The returned material is validated before it can be
/// placed on the wire.
pub(crate) fn oauth2_material(
    explicit: &ConnectionString,
    provider: Option<&OAuth2Provider>,
    config_base: Option<&Path>,
    allow_interactive: bool,
    cancel: Option<&ConnectCancel>,
) -> Result<(AuthMaterial, Option<CacheKey>), AuthError> {
    let merged = match provider {
        Some(provider) => merge_provider_defaults(explicit, provider),
        None => explicit.clone(),
    };
    let config = OAuth2Config::parse(&merged, config_base)?;
    let uid = merged.get("UID").filter(|uid| !uid.is_empty());

    let transport = crate::oauth::http::transport();
    let launcher = crate::oauth::browser::browser_launcher();
    let consent = crate::oauth::interactive::LoopbackConsent::new(
        config.redirect_uri.clone(),
        config.interactive_timeout,
        &*launcher,
        cancel,
    );
    let presenter = device::device_code_presenter();
    let clock = device::device_code_clock();
    let seams = DeviceFlowSeams {
        presenter: &*presenter,
        clock: clock.as_deref(),
        browser: &*launcher,
    };
    let acquisition = acquire_oauth2(
        &config,
        &*transport,
        TokenCache::global(),
        unix_now(),
        uid,
        allow_interactive,
        AcquisitionSeams {
            interactive: Some(&consent),
            device: Some(seams),
            cancel,
        },
    )?;
    let material = acquisition.auth.into_material();
    validate_material(&material)?;
    Ok((material, acquisition.cache_key))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{ApiKeyAuth, OAuth2Auth};
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::oauth::ConsentGrant;
    use crate::oauth::config::{ClientAuth, Flow, OAuth2Config};
    use crate::oauth::http::{FormRequest, HttpError, HttpResponse};
    use crate::oauth::pkce::CodeVerifier;

    struct EnvGuard {
        name: &'static str,
        previous: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(name: &'static str, value: &str) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(name, value) };
            Self { name, previous }
        }

        fn clear(name: &'static str) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: as above.
            unsafe { std::env::remove_var(name) };
            Self { name, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(self.name, value),
                    None => std::env::remove_var(self.name),
                }
            }
        }
    }

    fn cs(text: &str) -> ConnectionString {
        ConnectionString::parse(text).expect("connection string")
    }

    fn material_kind(material: &AuthMaterial) -> &'static str {
        match material.kind.as_ref().expect("kind") {
            auth_material::Kind::Anonymous(_) => "anonymous",
            auth_material::Kind::Basic(_) => "basic",
            auth_material::Kind::UidOnly(_) => "uid_only",
            auth_material::Kind::Bearer(_) => "bearer",
            auth_material::Kind::ApiKey(_) => "api_key",
            auth_material::Kind::Oauth2(_) => "oauth2",
        }
    }

    // --- Inference ---

    #[test]
    fn inference_selects_the_highest_family() {
        let all = cs("OAuth2AccessToken=t;ApiKey=k;ApiKeyName=x;BearerToken=b;UID=u;PWD=p");
        assert_eq!(infer_family(&all), Ok(Family::OAuth2));

        let api = cs("ApiKey=k;ApiKeyName=x;BearerToken=b;UID=u;PWD=p");
        assert_eq!(infer_family(&api), Ok(Family::ApiKey));
    }

    #[test]
    fn inference_does_not_fall_through_on_a_defect() {
        let defect = cs("OAuth2Preset=oidc;UID=u;PWD=p");
        assert_eq!(infer_family(&defect), Ok(Family::OAuth2));
        let error = build_validated_material(Family::OAuth2, &defect, None)
            .expect_err("a missing access token is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn pwd_without_uid_is_im001() {
        let error = infer_family(&cs("PWD=p")).expect_err("PWD without UID");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn uid_with_empty_pwd_is_basic() {
        let connection = cs("UID=u;PWD=");
        assert_eq!(infer_family(&connection), Ok(Family::Basic));
        let material = build_validated_material(Family::Basic, &connection, None).expect("basic");
        match material.kind.expect("kind") {
            auth_material::Kind::Basic(basic) => {
                assert_eq!(basic.user, "u");
                assert_eq!(basic.password, "");
            }
            other => panic!("expected Basic, got {other:?}"),
        }
    }

    #[test]
    fn uid_without_pwd_is_uid_only() {
        assert_eq!(infer_family(&cs("UID=u")), Ok(Family::UidOnly));
    }

    #[test]
    fn no_credential_key_is_anonymous() {
        assert_eq!(
            infer_family(&cs("DSN=mock;Server=x")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn unknown_and_vendor_keys_do_not_select_a_family() {
        assert_eq!(
            infer_family(&cs("Authentication=ActiveDirectoryPassword")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn keys_are_ascii_case_insensitive_and_first_occurrence_wins() {
        let mixed = cs("uid=first;UID=second;pwd=");
        assert_eq!(infer_family(&mixed), Ok(Family::Basic));
        let material = build_validated_material(Family::Basic, &mixed, None).expect("basic");
        match material.kind.expect("kind") {
            auth_material::Kind::Basic(basic) => assert_eq!(basic.user, "first"),
            other => panic!("expected Basic, got {other:?}"),
        }

        let token = cs("bearertokenfile=missing;BearerToken=literal");
        assert_eq!(infer_family(&token), Ok(Family::Bearer));
    }

    // --- Secret sources ---

    #[test]
    fn token_source_precedence_is_file_env_literal() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("secret.txt"), "from-file\n").expect("write");

        for (literal, file, env) in [
            ("BearerToken", "BearerTokenFile", "BearerTokenEnv"),
            ("ApiKey", "ApiKeyFile", "ApiKeyEnv"),
            (
                "OAuth2AccessToken",
                "OAuth2AccessTokenFile",
                "OAuth2AccessTokenEnv",
            ),
            (
                "OAuth2RefreshToken",
                "OAuth2RefreshTokenFile",
                "OAuth2RefreshTokenEnv",
            ),
        ] {
            let _env = EnvGuard::set(env, "from-env");
            let connection = cs(&format!(
                "{file}=secret.txt;{env}=FLEX_AUTH_SECRET;{literal}=from-literal"
            ));
            let resolved = resolve_token_source(&connection, Some(dir.path()), literal, file, env)
                .expect("resolve")
                .expect("selected");
            assert_eq!(resolved.expose(), "from-file", "{literal}");
        }
    }

    #[test]
    fn selected_token_source_does_not_fall_through() {
        let dir = tempfile::tempdir().expect("tempdir");
        let _env = EnvGuard::set("FLEX_AUTH_SECRET", "from-env");

        let unreadable =
            cs("BearerTokenFile=missing.txt;BearerTokenEnv=FLEX_AUTH_SECRET;BearerToken=literal");
        let error = resolve_token_source(
            &unreadable,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("an unreadable selected file is IM001");
        assert_eq!(error.sql_state, "IM001");

        std::fs::write(dir.path().join("empty.txt"), "\n \t\n").expect("write");
        let empty = cs("BearerTokenFile=empty.txt;BearerToken=literal");
        let error = resolve_token_source(
            &empty,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("an empty selected file is IM001");
        assert_eq!(error.sql_state, "IM001");

        let _unset = EnvGuard::clear("FLEX_AUTH_MISSING");
        let variable = cs("BearerTokenEnv=FLEX_AUTH_MISSING;BearerToken=literal");
        let error = resolve_token_source(
            &variable,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("an unset selected variable is IM001");
        assert_eq!(error.sql_state, "IM001");

        let _empty = EnvGuard::set("FLEX_AUTH_EMPTY", "");
        let variable = cs("BearerTokenEnv=FLEX_AUTH_EMPTY;BearerToken=literal");
        let error = resolve_token_source(
            &variable,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("an empty selected variable is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn secret_file_is_first_line_ascii_trimmed() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("secret.txt"),
            " \t token-value \r\nsecond\n",
        )
        .expect("write");
        let connection = cs("BearerTokenFile=secret.txt");
        let resolved = resolve_token_source(
            &connection,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect("resolve")
        .expect("selected");
        assert_eq!(resolved.expose(), "token-value");

        std::fs::write(dir.path().join("blank.txt"), "   \nsecond\n").expect("write");
        let blank = cs("BearerTokenFile=blank.txt");
        let error = resolve_token_source(
            &blank,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("an empty result is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn relative_secret_paths_resolve_against_the_config_directory() {
        let config_dir = tempfile::tempdir().expect("config dir");
        let cwd_dir = tempfile::tempdir().expect("cwd dir");
        std::fs::write(config_dir.path().join("token.txt"), "config-value\n").expect("config");
        std::fs::write(cwd_dir.path().join("token.txt"), "cwd-value\n").expect("cwd");

        let connection = cs("BearerTokenFile=token.txt");
        let resolved = resolve_token_source(
            &connection,
            Some(config_dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect("resolve")
        .expect("selected");
        assert_eq!(resolved.expose(), "config-value");

        // No `~` or environment expansion: the literal name is used as a path.
        let tilde = cs("BearerTokenFile=~/token.txt");
        let error = resolve_token_source(
            &tilde,
            Some(config_dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("no home expansion");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn api_key_location_defaults_to_header_and_rejects_unknown() {
        let header = cs("ApiKey=k;ApiKeyName=X-Api-Key");
        let material = build_validated_material(Family::ApiKey, &header, None).expect("header");
        match material.kind.expect("kind") {
            auth_material::Kind::ApiKey(api_key) => {
                assert_eq!(api_key.location, ApiKeyLocation::Header as i32)
            }
            other => panic!("expected ApiKey, got {other:?}"),
        }

        let query = cs("ApiKey=k;ApiKeyName=key;ApiKeyLocation=query");
        match build_validated_material(Family::ApiKey, &query, None)
            .expect("query")
            .kind
        {
            Some(auth_material::Kind::ApiKey(api_key)) => {
                assert_eq!(api_key.location, ApiKeyLocation::Query as i32)
            }
            other => panic!("expected ApiKey, got {other:?}"),
        }

        let invalid = cs("ApiKey=k;ApiKeyName=key;ApiKeyLocation=cookie");
        let error = build_validated_material(Family::ApiKey, &invalid, None)
            .expect_err("invalid location is IM001");
        assert_eq!(error.sql_state, "IM001");

        // A present-but-empty value is not absent: only token sources treat
        // empty as absent, and every value other than header/query is IM001.
        let empty = cs("ApiKey=k;ApiKeyName=key;ApiKeyLocation=");
        let error = build_validated_material(Family::ApiKey, &empty, None)
            .expect_err("an empty location is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn api_key_requires_a_name() {
        let connection = cs("ApiKey=k");
        let error = build_validated_material(Family::ApiKey, &connection, None)
            .expect_err("a missing name is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn empty_value_is_absent_for_token_sources_but_not_for_uid_pwd() {
        let token = cs("BearerToken=");
        assert_eq!(infer_family(&token), Ok(Family::Anonymous));

        let basic = cs("UID=u;PWD=");
        assert_eq!(infer_family(&basic), Ok(Family::Basic));

        // Non-token configuration keys select their family by presence.
        assert_eq!(infer_family(&cs("ApiKeyName=")), Ok(Family::ApiKey));
        assert_eq!(infer_family(&cs("OAuth2Scope=")), Ok(Family::OAuth2));
    }

    // --- Wire shape ---

    #[test]
    fn auth_material_builds_exactly_one_kind_per_family() {
        let cases = [
            (Family::Anonymous, "DSN=mock", "anonymous"),
            (Family::Basic, "UID=u;PWD=p", "basic"),
            (Family::UidOnly, "UID=u", "uid_only"),
            (Family::Bearer, "BearerToken=t", "bearer"),
            (Family::ApiKey, "ApiKey=k;ApiKeyName=key", "api_key"),
            (Family::OAuth2, "OAuth2AccessToken=t", "oauth2"),
        ];
        for (family, text, expected) in cases {
            let material =
                build_validated_material(family, &cs(text), None).expect("build material");
            assert_eq!(material_kind(&material), expected, "{family:?}");
        }
    }

    #[test]
    fn auth_material_rejects_empty_required_fields() {
        let cases = [
            AuthMaterial {
                kind: Some(auth_material::Kind::Basic(BasicAuth {
                    user: String::new(),
                    password: "p".to_owned(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::UidOnly(UidOnlyAuth {
                    user: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Bearer(BearerAuth {
                    token: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::ApiKey(ApiKeyAuth {
                    name: String::new(),
                    value: "v".to_owned(),
                    location: 0,
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::ApiKey(ApiKeyAuth {
                    name: "n".to_owned(),
                    value: String::new(),
                    location: 0,
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: String::new(),
                    token_type: "Bearer".to_owned(),
                    ..Default::default()
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "t".to_owned(),
                    token_type: String::new(),
                    ..Default::default()
                })),
            },
        ];
        for material in cases {
            let error = validate_material(&material).expect_err("empty required field");
            assert_eq!(error.sql_state, "HY000");
        }

        // Basic.password may be empty.
        let basic = AuthMaterial {
            kind: Some(auth_material::Kind::Basic(BasicAuth {
                user: "u".to_owned(),
                password: String::new(),
            })),
        };
        validate_material(&basic).expect("an empty password is valid");
    }

    #[test]
    fn non_bearer_oauth2_token_type_is_hy000() {
        for token_type in ["MAC", "bearer-ish", ""] {
            let material = AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "t".to_owned(),
                    token_type: token_type.to_owned(),
                    ..Default::default()
                })),
            };
            let error = validate_material(&material).expect_err("non-Bearer type");
            assert_eq!(error.sql_state, "HY000", "{token_type}");
        }

        let material = AuthMaterial {
            kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                access_token: "t".to_owned(),
                token_type: "bEaReR".to_owned(),
                ..Default::default()
            })),
        };
        validate_material(&material).expect("case-insensitive Bearer");
    }

    #[test]
    fn oauth2_auth_carries_only_access_token_expiry_scope_issuer() {
        let connection = cs(
            "OAuth2AccessToken=token;OAuth2Scope=a b;OAuth2Issuer=https://issuer;OAuth2RefreshToken=refresh;OAuth2ClientSecret=secret",
        );
        let material = build_validated_material(Family::OAuth2, &connection, None).expect("oauth2");
        match material.kind.expect("kind") {
            auth_material::Kind::Oauth2(oauth2) => {
                assert_eq!(oauth2.access_token, "token");
                assert_eq!(oauth2.token_type, "Bearer");
                assert_eq!(oauth2.expires_at_unix_seconds, 0);
                assert_eq!(oauth2.scope, "a b");
                assert_eq!(oauth2.issuer, "https://issuer");
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }
    }

    // --- Capability and merge ---

    #[test]
    fn auth_config_is_requested_only_when_advertised() {
        let both = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: true,
        };
        assert!(both.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
        };
        assert!(!config_only.sends_auth_config());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
        };
        assert!(!material_only.sends_auth_config());
    }

    #[test]
    fn connect_auth_is_sent_only_when_advertised() {
        assert!(
            AuthCapabilities {
                supports_auth_material: true,
                supports_auth_config: false,
            }
            .sends_connect_auth()
        );
        assert!(
            !AuthCapabilities {
                supports_auth_material: false,
                supports_auth_config: true,
            }
            .sends_connect_auth()
        );
        assert!(!AuthCapabilities::default().sends_connect_auth());
    }

    #[test]
    fn material_bit_alone_permits_connect_auth_and_config_alone_is_ignored() {
        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
        };
        assert!(material_only.sends_connect_auth());
        assert!(!material_only.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
        };
        assert!(!config_only.sends_connect_auth());
        assert!(!config_only.sends_auth_config());
    }

    #[test]
    fn sidecar_with_neither_bit_keeps_the_legacy_path() {
        let capabilities = AuthCapabilities::default();
        assert!(!capabilities.sends_connect_auth());
        assert!(!capabilities.sends_auth_config());
        assert!(Family::Bearer.requires_auth_material());
        assert!(Family::ApiKey.requires_auth_material());
        assert!(Family::OAuth2.requires_auth_material());
        assert!(!Family::Basic.requires_auth_material());
        assert!(!Family::UidOnly.requires_auth_material());
        assert!(!Family::Anonymous.requires_auth_material());
    }

    #[test]
    fn empty_methods_list_means_no_auth_configuration() {
        let reply = AuthConfigResponse {
            success: true,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Basic, &reply),
            Ok(Selection::Family(Family::Basic))
        );
    }

    #[test]
    fn explicit_values_win_over_sidecar_defaults() {
        let explicit = cs("OAuth2ClientId=app-client;OAuth2Scope=app-scope");
        let provider = OAuth2Provider {
            issuer: "https://issuer".to_owned(),
            authorization_endpoint: "https://issuer/authorize".to_owned(),
            token_endpoint: "https://issuer/token".to_owned(),
            default_scope: "sidecar-scope".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            flows: Vec::new(),
        };
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(merged.get("OAuth2ClientId"), Some("app-client"));
        assert_eq!(merged.get("OAuth2Scope"), Some("app-scope"));
        assert_eq!(merged.get("OAuth2Issuer"), Some("https://issuer"));
        assert_eq!(
            merged.get("OAuth2TokenEndpoint"),
            Some("https://issuer/token")
        );
    }

    #[test]
    fn sidecar_required_anonymous_is_selected_when_no_family_key_is_present() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Anonymous as i32],
            required: AuthMethod::Anonymous as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Anonymous, &reply),
            Ok(Selection::Family(Family::Anonymous))
        );
    }

    #[test]
    fn sidecar_required_family_without_a_material_source_is_im001() {
        for required in [
            AuthMethod::Basic,
            AuthMethod::UidOnly,
            AuthMethod::Bearer,
            AuthMethod::ApiKey,
        ] {
            let reply = AuthConfigResponse {
                success: true,
                methods: vec![required as i32],
                required: required as i32,
                ..Default::default()
            };
            let error = merge_selection(Family::Anonymous, &reply)
                .expect_err("no material source is IM001");
            assert_eq!(error.sql_state, "IM001", "{required:?}");
        }

        let oauth2 = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: Some(OAuth2Provider {
                issuer: "https://issuer".to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(matches!(
            merge_selection(Family::Anonymous, &oauth2),
            Ok(Selection::OAuth2Acquire(_))
        ));
    }

    #[test]
    fn auth_config_request_carries_connection_id_and_raw_string_with_no_secret() {
        let request = auth_config_request(7, "DSN=mock;UID=u;PWD=p");
        assert_eq!(request.connection_id, 7);
        assert_eq!(request.connection_string, "DSN=mock;UID=u;PWD=p");
        // The message has exactly the two fields the spec defines.
        let encoded = flex_odbc_proto::AuthConfigRequest {
            connection_id: request.connection_id,
            connection_string: request.connection_string.clone(),
        };
        assert_eq!(encoded, request);
    }

    // --- Redaction ---

    #[test]
    fn auth_material_debug_redacts_every_auth_secret() {
        let resolved = build_material(
            Family::Basic,
            &cs("UID=user-sentinel;PWD=password-sentinel"),
            None,
        )
        .expect("basic");
        let rendered = format!("{resolved:?}");
        assert!(!rendered.contains("password-sentinel"), "{rendered}");

        let resolved = build_material(Family::Bearer, &cs("BearerToken=bearer-sentinel"), None)
            .expect("bearer");
        assert!(!format!("{resolved:?}").contains("bearer-sentinel"));

        let resolved = build_material(
            Family::ApiKey,
            &cs("ApiKey=api-key-sentinel;ApiKeyName=key"),
            None,
        )
        .expect("api key");
        assert!(!format!("{resolved:?}").contains("api-key-sentinel"));

        let resolved = build_material(
            Family::OAuth2,
            &cs("OAuth2AccessToken=access-sentinel;OAuth2RefreshToken=refresh-sentinel;OAuth2ClientSecret=client-sentinel"),
            None,
        )
        .expect("oauth2");
        let rendered = format!("{resolved:?}");
        assert!(!rendered.contains("access-sentinel"), "{rendered}");
        assert!(!rendered.contains("refresh-sentinel"), "{rendered}");
        assert!(!rendered.contains("client-sentinel"), "{rendered}");
    }

    #[test]
    fn auth_diagnostics_name_the_key_or_source_never_the_value() {
        let dir = tempfile::tempdir().expect("tempdir");
        let connection = cs("BearerTokenFile=missing.txt;BearerToken=literal-sentinel");
        let error = resolve_token_source(
            &connection,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("unreadable file");
        assert!(
            error.message.contains("BearerTokenFile"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("literal-sentinel"),
            "{}",
            error.message
        );

        let _unset = EnvGuard::clear("FLEX_AUTH_MISSING_NAME");
        let variable = cs("BearerTokenEnv=FLEX_AUTH_MISSING_NAME;BearerToken=literal-sentinel");
        let error = resolve_token_source(
            &variable,
            Some(dir.path()),
            "BearerToken",
            "BearerTokenFile",
            "BearerTokenEnv",
        )
        .expect_err("unset variable");
        assert!(
            error.message.contains("BearerTokenEnv"),
            "{}",
            error.message
        );
        assert!(
            error.message.contains("FLEX_AUTH_MISSING_NAME"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("literal-sentinel"),
            "{}",
            error.message
        );
    }

    #[test]
    fn out_connection_string_echo_adds_no_secret_the_application_did_not_supply() {
        let _env = EnvGuard::set("FLEX_AUTH_ECHO_SECRET", "acquired-sentinel");
        let connection = cs("DSN=mock;UID=u;PWD=app-password;BearerTokenEnv=FLEX_AUTH_ECHO_SECRET");
        let material = build_validated_material(Family::Bearer, &connection, None).expect("bearer");

        let completed = "DSN=mock;UID=u;PWD=app-password;BearerTokenEnv=FLEX_AUTH_ECHO_SECRET;";
        let echo = echo_connection_string(completed);
        assert!(echo.contains("PWD=app-password"));
        assert!(!echo.contains("acquired-sentinel"));
        assert_eq!(material_kind(&material), "bearer");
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
                    body: br#"{"access_token":"access","token_type":"Bearer"}"#.to_vec(),
                },
                request: Mutex::new(None),
            }
        }

        fn sent(&self) -> FormRequest {
            self.request
                .lock()
                .expect("request")
                .clone()
                .expect("a token request was sent")
        }
    }

    impl HttpTransport for CapturingTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("an authorization-code exchange must not GET");
        }

        fn post_form(&self, request: &FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            *self.request.lock().expect("request") = Some(FormRequest {
                url: request.url.clone(),
                fields: request.fields.clone(),
                basic_authorization: request.basic_authorization.clone(),
            });
            Ok(self.response.clone())
        }
    }

    struct FakeConsent {
        code: String,
        redirect_uri: String,
        observed: Mutex<Option<(String, String, String)>>,
    }

    impl FakeConsent {
        fn new(code: &str, redirect_uri: &str) -> Self {
            Self {
                code: code.to_owned(),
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
            *self.observed.lock().expect("observed") = Some((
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
            authorization_endpoint: Some("https://issuer.example/authorize".to_owned()),
            token_endpoint: Some("https://issuer.example/token".to_owned()),
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: redirect_uri.to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
        }
    }

    struct DiscoveryTransport {
        body: &'static [u8],
    }

    impl HttpTransport for DiscoveryTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: self.body.to_vec(),
            })
        }

        fn post_form(&self, _: &FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST");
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
            authorization_endpoint: None,
            token_endpoint: None,
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: "http://127.0.0.1:0/callback".to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
        };
        let transport = DiscoveryTransport {
            body: br#"{"issuer":"https://issuer-no-authz.example","token_endpoint":"https://issuer-no-authz.example/token"}"#,
        };
        let error = resolve_endpoints(&config, &transport)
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
            AcquisitionSeams {
                interactive: Some(&consent),
                device: None,
                cancel: None,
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
            .lock()
            .expect("observed")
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
}
