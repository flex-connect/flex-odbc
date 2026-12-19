//! The OAuth2 HTTP seam and its production WinHTTP implementation.
//!
//! The transport returns a status, headers, and a body. Every request carries
//! the enterprise HTTP policy: the Windows system trust store and the proxy
//! (ADR 0009 decisions 5-6). The production client uses HTTPS and WinHTTP;
//! tests inject [`ScriptedTransport`] and assert the recorded policy. The
//! transport never logs a request or response body, an `Authorization` header,
//! a token, a code, a verifier, or a state value (ADR 0009 decision 9).

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeroize::{Zeroize, Zeroizing};

use crate::odbc::auth::AuthError;
use crate::secret::Secret;
use crate::sync::MutexExt;

/// One HTTP response. `body` is the raw bytes; callers parse it. The OAuth2
/// flows do not consume response headers, so the production transport leaves
/// `headers` empty; a scripted transport may populate it.
///
/// `body` is a zeroizing buffer so a response carrying a token is wiped when
/// the response drops. `Debug` prints only the status, header count, and body
/// length: the body can contain a token, so it is never printed.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Zeroizing<Vec<u8>>,
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("header_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// A transport failure. The message names the action and a Windows error code;
/// it never contains request material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpError {
    pub message: String,
}

impl HttpError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// How endpoint certificates are validated.
///
/// There is no insecure, plaintext, or custom-root variant: the Windows system
/// trust store is the only trust source (ADR 0009 decision 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsPolicy {
    /// The Windows system trust store.
    System,
}

/// How an OAuth2 request reaches the endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyPolicy {
    /// The machine/user WinHTTP configuration, including automatic detection.
    System,
    /// A direct connection with no proxy.
    None,
    /// One explicit plaintext HTTP proxy for every request, with no bypass
    /// list.
    Explicit { host: String, port: u16 },
}

/// The enterprise HTTP policy applied to every OAuth2 request (ADR 0009
/// decisions 5-6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpPolicy {
    pub tls: TlsPolicy,
    pub proxy: ProxyPolicy,
}

impl Default for HttpPolicy {
    fn default() -> Self {
        Self {
            tls: TlsPolicy::System,
            proxy: ProxyPolicy::System,
        }
    }
}

impl HttpPolicy {
    /// The record a scripted transport keeps: the proxy summary, never trust
    /// material.
    fn recorded(&self) -> RecordedHttpPolicy {
        let proxy = match &self.proxy {
            ProxyPolicy::System => RecordedProxyPolicy::System,
            ProxyPolicy::None => RecordedProxyPolicy::None,
            ProxyPolicy::Explicit { host, port } => RecordedProxyPolicy::Explicit {
                host: host.clone(),
                port: *port,
            },
        };
        RecordedHttpPolicy {
            tls: RecordedTlsPolicy::System,
            proxy,
        }
    }
}

/// A recorded TLS policy. `System` is the only variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordedTlsPolicy {
    System,
}

/// A recorded proxy policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedProxyPolicy {
    System,
    None,
    Explicit { host: String, port: u16 },
}

/// The policy a [`RecordedHttpRequest`] carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedHttpPolicy {
    pub tls: RecordedTlsPolicy,
    pub proxy: RecordedProxyPolicy,
}

/// One form POST. The optional `Authorization` value carries RFC 6749 §2.3.1
/// HTTP Basic client authentication; the form fields carry everything else.
#[derive(Clone)]
pub(crate) struct FormRequest {
    pub url: String,
    pub fields: Vec<(String, String)>,
    pub basic_authorization: Option<Secret<String>>,
}

/// A host-side cancellation window a blocking HTTP exchange observes (F7).
///
/// The DBC's connect window and the mid-session acquisition window both
/// implement it, so a production adapter can abort an in-flight request and a
/// scripted transport can release a stalled one.
pub(crate) trait ExchangeCancel: Send + Sync {
    /// Whether the window has already been signalled.
    fn is_cancelled(&self) -> bool;

    /// Wait up to `duration` for the window to be signalled, returning whether
    /// it is.
    fn wait_timeout(&self, duration: Duration) -> bool;
}

impl ExchangeCancel for crate::oauth::ConnectCancel {
    fn is_cancelled(&self) -> bool {
        crate::oauth::ConnectCancel::is_cancelled(self)
    }

    fn wait_timeout(&self, duration: Duration) -> bool {
        crate::oauth::ConnectCancel::wait_timeout(self, duration)
    }
}

/// The HTTP seam. Tests inject a scripted transport; production uses
/// [`WinHttpTransport`]. The transport carries the [`HttpPolicy`] the engine
/// selected for the connection.
pub(crate) trait HttpTransport: Send + Sync {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError>;

    fn post_form(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError>;

    /// Like [`HttpTransport::post_form`], but the blocking exchange observes a
    /// host-side cancellation window and one whole-exchange `timeout` (F7).
    /// A transport that does not implement the abort seam falls back to
    /// [`HttpTransport::post_form`].
    fn post_form_with_cancel(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        let _ = cancel;
        self.post_form(request, timeout)
    }
}

/// Percent-encode an unreserved-set query or form component (RFC 3986 §2.3).
pub(crate) fn percent_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
    encoded
}

/// Encode `request.fields` as `application/x-www-form-urlencoded`.
///
/// The secret form fields (`client_secret`, `code`, `code_verifier`,
/// `refresh_token`, and `device_code`) are zeroized in `request` after they
/// are written into the returned body, so no copy outlives the exchange.
pub(crate) fn encode_form(request: &mut FormRequest) -> Zeroizing<String> {
    const SECRET_FIELDS: [&str; 5] = [
        "client_secret",
        "code",
        "code_verifier",
        "refresh_token",
        "device_code",
    ];
    let mut encoded = Zeroizing::new(String::new());
    for (index, (name, value)) in request.fields.iter().enumerate() {
        if index != 0 {
            encoded.push('&');
        }
        let encoded_name = Zeroizing::new(percent_encode(name));
        encoded.push_str(encoded_name.as_str());
        encoded.push('=');
        let encoded_value = Zeroizing::new(percent_encode(value));
        encoded.push_str(encoded_value.as_str());
    }
    for (name, value) in &mut request.fields {
        if SECRET_FIELDS.contains(&name.as_str()) {
            value.zeroize();
        }
    }
    encoded
}

/// The request headers for one form POST: `Content-Type` and, when the
/// request carries HTTP Basic client authentication, `Authorization`.
///
/// Both names and values are zeroizing so the Basic credential copy is wiped
/// when the header list drops after the request.
pub(crate) fn form_request_headers(
    request: &FormRequest,
) -> Vec<(Zeroizing<String>, Zeroizing<String>)> {
    let mut headers = vec![(
        Zeroizing::new("Content-Type".to_owned()),
        Zeroizing::new("application/x-www-form-urlencoded".to_owned()),
    )];
    if let Some(authorization) = &request.basic_authorization {
        headers.push((
            Zeroizing::new("Authorization".to_owned()),
            Zeroizing::new(authorization.expose().clone()),
        ));
    }
    headers
}

/// Map a 3xx response status to a protocol error before parsing its body.
///
/// Redirects are never followed; the message names the status only.
pub(crate) fn reject_redirect(status: u16) -> Result<(), AuthError> {
    if (300..=399).contains(&status) {
        return Err(AuthError::protocol(format!(
            "the OAuth2 endpoint returned HTTP status {status}; redirects are not followed"
        )));
    }
    Ok(())
}

/// A deterministic discovery response for the scripted transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryMode {
    /// A document whose issuer matches the configured issuer.
    Success,
    /// The document's issuer differs from the configured issuer (`IM001`).
    IssuerMismatch,
    /// The document omits `token_endpoint` (`HY000`).
    MissingTokenEndpoint,
    /// The document advertises an `http` token endpoint (`HY000`).
    NonHttpsEndpoint,
    /// The document body is not valid JSON (`HY000`).
    MalformedDiscovery,
    /// The discovery endpoint answers a non-success status (`08001`).
    HttpError,
    /// The TLS handshake fails (`08001`).
    NetworkFailure,
    /// The first discovery GET succeeds and every later GET fails with the
    /// same network/TLS error as [`DiscoveryMode::NetworkFailure`].
    SuccessThenNetworkFailure,
}

/// A deterministic device authorization response for the scripted transport
/// (RFC 8628 §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAuthorizationMode {
    /// Every required field, `verification_uri_complete`, and `interval=5`.
    Success,
    /// Every required field, no `verification_uri_complete`, no `interval`.
    Minimal,
    /// Omits `device_code` (`HY000`).
    MissingDeviceCode,
    /// Omits `user_code` (`HY000`).
    MissingUserCode,
    /// Omits `verification_uri` (`HY000`).
    MissingVerificationUri,
    /// Omits `expires_in` (`HY000`).
    MissingExpiresIn,
    /// A body that is not valid JSON (`HY000`).
    Malformed,
    /// A non-success status with no OAuth `error` (`HY000`).
    HttpError,
    /// A non-success status with `{"error":"invalid_client"}` (`28000`).
    OAuthError,
    /// The request exceeds its deadline (`08001`).
    Timeout,
}

/// The RFC 8628 device access token grant type.
pub(crate) const DEVICE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// A deterministic token response for the scripted transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenMode {
    /// `access_token`, `token_type=Bearer`, and an `expires_in`.
    Success,
    /// `{"error":"invalid_grant"}` (`28000`).
    InvalidGrant,
    /// `{"error":"access_denied"}` (`28000`).
    AccessDenied,
    /// A token type other than `Bearer` (`HY000`).
    NonBearerType,
    /// A body that is not valid JSON (`HY000`).
    MalformedToken,
    /// The request exceeds its deadline (`08001`).
    Timeout,
    /// A success reply that also rotates the refresh token.
    RotatedRefresh,
    /// A token `POST` that stays blocked until the host-side cancel window is
    /// signalled or the configured deadline passes (F7).
    Stalled,
    /// The first device poll is `authorization_pending`, the second a token.
    DevicePendingThenSuccess,
    /// Device polls are `slow_down`, then `authorization_pending`, then a token.
    DeviceSlowDownThenSuccess,
    /// Every device poll is `{"error":"expired_token"}` (`28000`).
    ExpiredToken,
    /// A device poll answers a non-JSON-object body on a success status
    /// (`HY000`).
    DeviceMalformedError,
    /// A token reply under the non-default keys of a renamed field map.
    RenamedFields,
}

/// One request the [`ScriptedTransport`] observed.
///
/// It records the endpoint and only the non-secret form fields. A secret field
/// (`code`, `code_verifier`, `device_code`, `user_code`, `refresh_token`,
/// `client_secret`, an access token, or a password) is kept by name in
/// `secret_fields` so its presence is observable without storing its value. A
/// Basic `Authorization` value is likewise reduced to whether it was present,
/// so no credential is exposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedHttpRequest {
    pub method: &'static str,
    pub url: String,
    pub fields: Vec<(String, String)>,
    /// The names of secret form fields, without their values.
    pub secret_fields: Vec<String>,
    pub has_basic_authorization: bool,
    /// The TLS and proxy policy the transport was given for this request.
    pub policy: RecordedHttpPolicy,
    /// The one whole-exchange deadline the caller handed the transport.
    pub timeout: Duration,
}

/// A form field whose value must never be stored or printed.
fn is_secret_form_field(name: &str) -> bool {
    matches!(
        name,
        "code"
            | "code_verifier"
            | "device_code"
            | "user_code"
            | "refresh_token"
            | "client_secret"
            | "access_token"
            | "id_token"
            | "password"
    )
}

impl RecordedHttpRequest {
    fn from_form(request: &FormRequest, policy: &HttpPolicy, timeout: Duration) -> Self {
        let mut fields = Vec::new();
        let mut secret_fields = Vec::new();
        for (name, value) in &request.fields {
            if is_secret_form_field(name) {
                secret_fields.push(name.clone());
            } else {
                fields.push((name.clone(), value.clone()));
            }
        }
        Self {
            method: "POST",
            url: request.url.clone(),
            fields,
            secret_fields,
            has_basic_authorization: request.basic_authorization.is_some(),
            policy: policy.recorded(),
            timeout,
        }
    }

    /// The value of one non-secret form field, if the request carried it.
    pub fn field(&self, name: &str) -> Option<&str> {
        if is_secret_form_field(name) {
            return None;
        }
        self.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether the request carried one form field, secret or not.
    pub fn has_field(&self, name: &str) -> bool {
        self.fields.iter().any(|(key, _)| key == name)
            || self.secret_fields.iter().any(|key| key == name)
    }
}

/// A headless OIDC server for tests and the conformance harness.
///
/// `get_json` answers the discovery document and `post_form` answers the token
/// endpoint according to the configured modes. It never contacts the network
/// and records only non-secret request fields.
pub struct ScriptedTransport {
    discovery: DiscoveryMode,
    device_authorization: DeviceAuthorizationMode,
    token: TokenMode,
    requests: Mutex<Vec<RecordedHttpRequest>>,
    replies: Mutex<u64>,
    device_polls: Mutex<u64>,
    discovery_fetches: AtomicUsize,
    after_token_post: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Default for ScriptedTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedTransport {
    /// A transport whose discovery, device authorization, and token responses
    /// all succeed.
    pub fn new() -> Self {
        Self {
            discovery: DiscoveryMode::Success,
            device_authorization: DeviceAuthorizationMode::Success,
            token: TokenMode::Success,
            requests: Mutex::new(Vec::new()),
            replies: Mutex::new(0),
            device_polls: Mutex::new(0),
            discovery_fetches: AtomicUsize::new(0),
            after_token_post: Mutex::new(None),
        }
    }

    /// Set the discovery response mode.
    pub fn discovery(mut self, mode: DiscoveryMode) -> Self {
        self.discovery = mode;
        self
    }

    /// Set the device authorization response mode.
    pub fn device_authorization(mut self, mode: DeviceAuthorizationMode) -> Self {
        self.device_authorization = mode;
        self
    }

    /// Set the token response mode.
    pub fn token(mut self, mode: TokenMode) -> Self {
        self.token = mode;
        self
    }

    /// Run `callback` once, after the next token `POST` produces its reply and
    /// before the exchange returns it. A test uses it to signal the host-side
    /// cancel window at a deterministic point (F7).
    pub fn after_token_post(mut self, callback: impl FnOnce() + Send + 'static) -> Self {
        self.after_token_post = Mutex::new(Some(Box::new(callback)));
        self
    }

    /// Every request this transport observed, in order.
    pub fn requests(&self) -> Vec<RecordedHttpRequest> {
        self.requests.lock_recover().clone()
    }

    /// The token requests only.
    pub fn token_requests(&self) -> Vec<RecordedHttpRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.method == "POST")
            .collect()
    }

    /// The discovery requests only.
    pub fn discovery_requests(&self) -> Vec<RecordedHttpRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.method == "GET")
            .collect()
    }

    fn record(&self, request: RecordedHttpRequest) {
        self.requests.lock_recover().push(request);
    }

    fn next_reply(&self) -> u64 {
        let mut replies = self.replies.lock_recover();
        *replies += 1;
        *replies
    }

    fn last_reply(&self) -> u64 {
        *self.replies.lock_recover()
    }

    fn discovery_success_body(issuer: &str) -> Vec<u8> {
        serde_json::json!({
            "issuer": issuer,
            "authorization_endpoint": "https://authorize.flex-odbc.test/authorize",
            "token_endpoint": "https://token.flex-odbc.test/token",
        })
        .to_string()
        .into_bytes()
    }

    fn discovery_response(&self, url: &str) -> Result<HttpResponse, HttpError> {
        let issuer = url
            .strip_suffix("/.well-known/openid-configuration")
            .unwrap_or(url);
        let (status, body) = match self.discovery {
            DiscoveryMode::Success => (200, Self::discovery_success_body(issuer)),
            DiscoveryMode::SuccessThenNetworkFailure => {
                if self.discovery_fetches.fetch_add(1, Ordering::SeqCst) > 0 {
                    return Err(HttpError::new(
                        "the scripted discovery TLS certificate was not trusted",
                    ));
                }
                (200, Self::discovery_success_body(issuer))
            }
            DiscoveryMode::IssuerMismatch => (
                200,
                serde_json::json!({
                    "issuer": "https://issuer-mismatch.invalid",
                    "authorization_endpoint": "https://authorize.flex-odbc.test/authorize",
                    "token_endpoint": "https://token.flex-odbc.test/token",
                })
                .to_string()
                .into_bytes(),
            ),
            DiscoveryMode::MissingTokenEndpoint => (
                200,
                serde_json::json!({
                    "issuer": issuer,
                    "authorization_endpoint": "https://authorize.flex-odbc.test/authorize",
                })
                .to_string()
                .into_bytes(),
            ),
            DiscoveryMode::NonHttpsEndpoint => (
                200,
                serde_json::json!({
                    "issuer": issuer,
                    "authorization_endpoint": "https://authorize.flex-odbc.test/authorize",
                    "token_endpoint": "http://token.flex-odbc.test/token",
                })
                .to_string()
                .into_bytes(),
            ),
            DiscoveryMode::MalformedDiscovery => (200, b"{ this is not JSON".to_vec()),
            DiscoveryMode::HttpError => (503, Vec::new()),
            DiscoveryMode::NetworkFailure => {
                return Err(HttpError::new(
                    "the scripted discovery TLS certificate was not trusted",
                ));
            }
        };
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body: Zeroizing::new(body),
        })
    }

    fn next_device_poll(&self) -> u64 {
        let mut polls = self.device_polls.lock_recover();
        *polls += 1;
        *polls
    }

    fn device_authorization_response(&self) -> Result<HttpResponse, HttpError> {
        if self.device_authorization == DeviceAuthorizationMode::Timeout {
            return Err(HttpError::new(
                "the scripted device authorization request exceeded its deadline",
            ));
        }
        if self.device_authorization == DeviceAuthorizationMode::HttpError {
            return Ok(HttpResponse {
                status: 503,
                headers: Vec::new(),
                body: Zeroizing::new(Vec::new()),
            });
        }
        if self.device_authorization == DeviceAuthorizationMode::OAuthError {
            return Ok(HttpResponse {
                status: 400,
                headers: Vec::new(),
                body: Zeroizing::new(br#"{"error":"invalid_client"}"#.to_vec()),
            });
        }

        let mut body = serde_json::json!({
            "device_code": "scripted-device-code",
            "user_code": "ABCD-1234",
            "verification_uri": "https://verify.flex-odbc.test/device",
            "verification_uri_complete":
                "https://verify.flex-odbc.test/device?user_code=ABCD-1234",
            "expires_in": 3600,
            "interval": 5,
        });
        if let Some(object) = body.as_object_mut() {
            match self.device_authorization {
                DeviceAuthorizationMode::Success => {}
                DeviceAuthorizationMode::Minimal => {
                    object.remove("verification_uri_complete");
                    object.remove("interval");
                }
                DeviceAuthorizationMode::MissingDeviceCode => {
                    object.remove("device_code");
                }
                DeviceAuthorizationMode::MissingUserCode => {
                    object.remove("user_code");
                }
                DeviceAuthorizationMode::MissingVerificationUri => {
                    object.remove("verification_uri");
                }
                DeviceAuthorizationMode::MissingExpiresIn => {
                    object.remove("expires_in");
                }
                DeviceAuthorizationMode::Malformed => {
                    return Ok(HttpResponse {
                        status: 200,
                        headers: Vec::new(),
                        body: Zeroizing::new(b"{ this is not JSON".to_vec()),
                    });
                }
                DeviceAuthorizationMode::HttpError
                | DeviceAuthorizationMode::OAuthError
                | DeviceAuthorizationMode::Timeout => unreachable!("handled above"),
            }
        }
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(body.to_string().into_bytes()),
        })
    }

    fn success_token(&self) -> HttpResponse {
        let reply = self.next_reply();
        let mut body = serde_json::json!({
            "access_token": format!("scripted-access-{reply}"),
            "token_type": "Bearer",
            "expires_in": 3600,
        });
        if self.token == TokenMode::RotatedRefresh {
            body["refresh_token"] = serde_json::Value::String(format!("scripted-refresh-{reply}"));
        }
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(body.to_string().into_bytes()),
        }
    }

    /// A token reply under the non-default keys a renamed field map names.
    fn renamed_fields_token(&self) -> HttpResponse {
        let reply = self.next_reply();
        let body = serde_json::json!({
            "renamed_access_token": format!("renamed-access-{reply}"),
            "renamed_token_type": "Bearer",
            "renamed_expires_in": 3600,
            "renamed_refresh_token": format!("renamed-refresh-{reply}"),
            "renamed_scope": "read",
        });
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(body.to_string().into_bytes()),
        }
    }

    fn oauth_error(&self, code: &str) -> HttpResponse {
        HttpResponse {
            status: 400,
            headers: Vec::new(),
            body: Zeroizing::new(format!(r#"{{"error":"{code}"}}"#).into_bytes()),
        }
    }

    fn device_token_response(&self) -> Result<HttpResponse, HttpError> {
        match self.token {
            TokenMode::DevicePendingThenSuccess => {
                if self.next_device_poll() == 1 {
                    Ok(self.oauth_error("authorization_pending"))
                } else {
                    Ok(self.success_token())
                }
            }
            TokenMode::DeviceSlowDownThenSuccess => match self.next_device_poll() {
                1 => Ok(self.oauth_error("slow_down")),
                2 => Ok(self.oauth_error("authorization_pending")),
                _ => Ok(self.success_token()),
            },
            TokenMode::ExpiredToken => Ok(self.oauth_error("expired_token")),
            TokenMode::AccessDenied => Ok(self.oauth_error("access_denied")),
            TokenMode::InvalidGrant => Ok(self.oauth_error("invalid_grant")),
            TokenMode::DeviceMalformedError => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(b"not a JSON object".to_vec()),
            }),
            TokenMode::Timeout => Err(HttpError::new(
                "the scripted token request exceeded its deadline",
            )),
            TokenMode::NonBearerType => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(
                    br#"{"access_token":"scripted-access","token_type":"mac"}"#.to_vec(),
                ),
            }),
            TokenMode::MalformedToken => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(b"not JSON".to_vec()),
            }),
            TokenMode::Success | TokenMode::RotatedRefresh => Ok(self.success_token()),
            TokenMode::RenamedFields => Ok(self.renamed_fields_token()),
            TokenMode::Stalled => unreachable!("the stall seam handles this mode"),
        }
    }

    fn token_response(&self, request: &FormRequest) -> Result<HttpResponse, HttpError> {
        let device_grant = request
            .fields
            .iter()
            .any(|(name, value)| name == "grant_type" && value == DEVICE_GRANT_TYPE);
        if device_grant {
            return self.device_token_response();
        }
        match self.token {
            TokenMode::Success => Ok(self.success_token()),
            TokenMode::RotatedRefresh => {
                // A refresh must carry the token the previous reply issued; a
                // stale token is `invalid_grant`, so a later success proves
                // the cache wrote and reused the rotated value.
                if let Some((_, sent)) = request
                    .fields
                    .iter()
                    .find(|(name, _)| name == "refresh_token")
                {
                    let expected = format!("scripted-refresh-{}", self.last_reply());
                    if sent != &expected {
                        return Ok(self.oauth_error("invalid_grant"));
                    }
                }
                Ok(self.success_token())
            }
            TokenMode::InvalidGrant => Ok(self.oauth_error("invalid_grant")),
            TokenMode::AccessDenied => Ok(self.oauth_error("access_denied")),
            TokenMode::NonBearerType => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(
                    br#"{"access_token":"scripted-access","token_type":"mac"}"#.to_vec(),
                ),
            }),
            TokenMode::MalformedToken => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(b"not JSON".to_vec()),
            }),
            TokenMode::Timeout => Err(HttpError::new(
                "the scripted token request exceeded its deadline",
            )),
            TokenMode::RenamedFields => Ok(self.renamed_fields_token()),
            TokenMode::Stalled => unreachable!("the stall seam handles this mode"),
            // The device-grant variants degrade to a success token off the
            // device grant so a mixed script never stalls another flow.
            TokenMode::DevicePendingThenSuccess
            | TokenMode::DeviceSlowDownThenSuccess
            | TokenMode::ExpiredToken
            | TokenMode::DeviceMalformedError => Ok(self.success_token()),
        }
    }

    /// Keep a token `POST` blocked until the cancel window is signalled or the
    /// one whole-exchange deadline passes (F7).
    fn stall(
        &self,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        let deadline = Instant::now() + timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(HttpError::new(
                    "the scripted token request exceeded its deadline",
                ));
            }
            let slice = (deadline - now).min(Duration::from_millis(10));
            match cancel {
                Some(cancel) => {
                    if cancel.wait_timeout(slice) {
                        return Err(HttpError::new("the scripted token request was canceled"));
                    }
                }
                None => std::thread::sleep(slice),
            }
        }
    }
}

impl ScriptedTransport {
    /// Answer one discovery GET and record it under `policy`.
    fn get_json_with_policy(
        &self,
        url: &str,
        policy: &HttpPolicy,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        self.record(RecordedHttpRequest {
            method: "GET",
            url: url.to_owned(),
            fields: Vec::new(),
            secret_fields: Vec::new(),
            has_basic_authorization: false,
            policy: policy.recorded(),
            timeout,
        });
        self.discovery_response(url)
    }

    /// Answer one form POST and record it under `policy`.
    fn post_form_with_policy(
        &self,
        request: &FormRequest,
        policy: &HttpPolicy,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        self.record(RecordedHttpRequest::from_form(request, policy, timeout));
        // The device authorization request carries no `grant_type`; every token
        // request does.
        let is_token_request = request.fields.iter().any(|(name, _)| name == "grant_type");
        if !is_token_request {
            return self.device_authorization_response();
        }
        if self.token == TokenMode::Stalled {
            return self.stall(timeout, cancel);
        }
        let response = self.token_response(request)?;
        let callback = self.after_token_post.lock_recover().take();
        if let Some(callback) = callback {
            callback();
        }
        Ok(response)
    }
}

/// A scripted transport carries the default policy when used directly; the
/// engine wraps the installed one with the connection's [`HttpPolicy`].
impl HttpTransport for ScriptedTransport {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        self.get_json_with_policy(url, &HttpPolicy::default(), timeout)
    }

    fn post_form(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        self.post_form_with_policy(request, &HttpPolicy::default(), timeout, None)
    }

    fn post_form_with_cancel(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        self.post_form_with_policy(request, &HttpPolicy::default(), timeout, cancel)
    }
}

impl HttpTransport for Arc<ScriptedTransport> {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        (**self).get_json(url, timeout)
    }

    fn post_form(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        (**self).post_form(request, timeout)
    }

    fn post_form_with_cancel(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        (**self).post_form_with_cancel(request, timeout, cancel)
    }
}

/// A scripted transport paired with the policy the engine selected for this
/// connection, so every recorded request carries it.
struct PolicyTransport {
    inner: Arc<ScriptedTransport>,
    policy: HttpPolicy,
}

impl HttpTransport for PolicyTransport {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        self.inner.get_json_with_policy(url, &self.policy, timeout)
    }

    fn post_form(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        self.inner
            .post_form_with_policy(request, &self.policy, timeout, None)
    }

    fn post_form_with_cancel(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        self.inner
            .post_form_with_policy(request, &self.policy, timeout, cancel)
    }
}

/// Test seam: the scripted OIDC server the OAuth2 engine uses instead of the
/// production transport. Production never installs one.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_TRANSPORT: Mutex<Option<Arc<ScriptedTransport>>> = Mutex::new(None);

/// Install a scripted transport for the next connect and return a handle the
/// caller keeps to inspect what it recorded.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_transport(transport: ScriptedTransport) -> Arc<ScriptedTransport> {
    let transport = Arc::new(transport);
    *SCRIPTED_TRANSPORT.lock_recover() = Some(Arc::clone(&transport));
    transport
}

/// Remove and return the installed scripted transport, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_transport() -> Option<Arc<ScriptedTransport>> {
    SCRIPTED_TRANSPORT.lock_recover().take()
}

/// The installed scripted transport, captured into an environment's seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_transport() -> Option<Arc<ScriptedTransport>> {
    SCRIPTED_TRANSPORT.lock_recover().clone()
}

/// The transport the engine uses: the captured scripted transport, otherwise
/// the production WinHTTP client. Both apply `policy` to every request.
pub(crate) fn transport_with(
    policy: &HttpPolicy,
    scripted: Option<Arc<ScriptedTransport>>,
) -> Box<dyn HttpTransport> {
    match scripted {
        Some(transport) => Box::new(PolicyTransport {
            inner: transport,
            policy: policy.clone(),
        }),
        None => Box::new(WinHttpTransport {
            policy: policy.clone(),
        }),
    }
}

/// The production transport: a fresh WinHTTP session per request, delegated to
/// the platform helper.
#[cfg(windows)]
pub(crate) struct WinHttpTransport {
    policy: HttpPolicy,
}

#[cfg(windows)]
impl HttpTransport for WinHttpTransport {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        let response = crate::platform::winhttp::https_request(
            "GET",
            url,
            &[],
            None,
            &self.policy,
            timeout,
            None,
        )
        .map_err(|error| HttpError::new(error.message))?;
        Ok(HttpResponse {
            status: response.status,
            headers: response.headers,
            body: response.body,
        })
    }

    fn post_form(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        self.post_form_with_cancel(request, timeout, None)
    }

    fn post_form_with_cancel(
        &self,
        request: &mut FormRequest,
        timeout: Duration,
        cancel: Option<&dyn ExchangeCancel>,
    ) -> Result<HttpResponse, HttpError> {
        let body = encode_form(request);
        let headers = form_request_headers(request);
        let response = crate::platform::winhttp::https_request(
            "POST",
            &request.url,
            &headers,
            Some(body.as_bytes()),
            &self.policy,
            timeout,
            cancel,
        )
        .map_err(|error| HttpError::new(error.message))?;
        Ok(HttpResponse {
            status: response.status,
            headers: response.headers,
            body: response.body,
        })
    }
}

#[cfg(not(windows))]
pub(crate) struct WinHttpTransport {
    policy: HttpPolicy,
}

#[cfg(not(windows))]
impl HttpTransport for WinHttpTransport {
    fn get_json(&self, _url: &str, _timeout: Duration) -> Result<HttpResponse, HttpError> {
        let _ = &self.policy;
        Err(HttpError::new("the OAuth2 HTTP client requires Windows"))
    }

    fn post_form(
        &self,
        _request: &mut FormRequest,
        _timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        let _ = &self.policy;
        Err(HttpError::new("the OAuth2 HTTP client requires Windows"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explicit_policy() -> HttpPolicy {
        HttpPolicy {
            tls: TlsPolicy::System,
            proxy: ProxyPolicy::Explicit {
                host: "proxy.example".to_owned(),
                port: 3128,
            },
        }
    }

    #[test]
    fn scripted_transport_records_the_tls_and_proxy_policy() {
        let transport = ScriptedTransport::new();
        let policy = explicit_policy();
        let timeout = Duration::from_secs(1);

        transport
            .get_json_with_policy(
                "https://issuer.example/.well-known/openid-configuration",
                &policy,
                timeout,
            )
            .expect("discovery");
        let request = FormRequest {
            url: "https://issuer.example/token".to_owned(),
            fields: vec![("grant_type".to_owned(), "client_credentials".to_owned())],
            basic_authorization: None,
        };
        transport
            .post_form_with_policy(&request, &policy, timeout, None)
            .expect("token");

        let requests = transport.requests();
        assert_eq!(requests.len(), 2, "discovery then token: {requests:?}");
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[1].method, "POST");
        for request in requests {
            assert_eq!(request.policy.tls, RecordedTlsPolicy::System);
            assert_eq!(
                request.policy.proxy,
                RecordedProxyPolicy::Explicit {
                    host: "proxy.example".to_owned(),
                    port: 3128,
                }
            );
        }
    }

    #[test]
    fn recorded_policy_is_system_trust_and_never_trust_material() {
        let transport = ScriptedTransport::new();
        let policy = explicit_policy();
        transport
            .get_json_with_policy(
                "https://issuer.example/.well-known/openid-configuration",
                &policy,
                Duration::from_secs(1),
            )
            .expect("discovery");

        let request = transport.requests().remove(0);
        assert_eq!(request.policy.tls, RecordedTlsPolicy::System);
        for printed in [format!("{:?}", policy), format!("{:?}", request)] {
            for forbidden in ["CERTIFICATE", "BEGIN", "fingerprint", "CustomRoots"] {
                assert!(!printed.contains(forbidden), "{printed}");
            }
        }
    }

    #[test]
    fn oauth_form_secret_fields_are_zeroized_after_encoding() {
        let secrets = [
            ("client_secret", "client-secret-value"),
            ("code", "authorization-code-value"),
            ("code_verifier", "verifier-value"),
            ("refresh_token", "refresh-value"),
            ("device_code", "device-value"),
        ];
        let mut fields = vec![
            ("grant_type".to_owned(), "authorization_code".to_owned()),
            ("client_id".to_owned(), "client".to_owned()),
        ];
        for (name, value) in secrets {
            fields.push((name.to_owned(), value.to_owned()));
        }
        let mut request = FormRequest {
            url: "https://token.flex-odbc.test/token".to_owned(),
            fields,
            basic_authorization: None,
        };
        let body = encode_form(&mut request);
        for (name, value) in secrets {
            let stored = request
                .fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, stored)| stored.as_str());
            assert_eq!(stored, Some(""), "{name} is zeroized");
            assert_eq!(
                body.matches(value).count(),
                1,
                "{name} appears once in the encoded body"
            );
        }
        assert!(body.contains("grant_type=authorization_code"));
    }

    #[test]
    fn tls_and_proxy_policy_have_no_custom_or_insecure_variant() {
        // The matches are exhaustive: adding a custom-root, insecure, or
        // plaintext variant would fail to compile here.
        match TlsPolicy::System {
            TlsPolicy::System => {}
        }
        for proxy in [
            ProxyPolicy::System,
            ProxyPolicy::None,
            ProxyPolicy::Explicit {
                host: "proxy.example".to_owned(),
                port: 3128,
            },
        ] {
            match proxy {
                ProxyPolicy::System => {}
                ProxyPolicy::None => {}
                ProxyPolicy::Explicit { .. } => {}
            }
        }
    }

    #[test]
    fn http_response_body_is_a_zeroizing_buffer() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(b"token-sentinel".to_vec()),
        };
        let body: &Zeroizing<Vec<u8>> = &response.body;
        assert_eq!(body.as_slice(), b"token-sentinel");
    }

    #[test]
    fn http_response_debug_prints_only_status_header_count_and_body_length() {
        let response = HttpResponse {
            status: 200,
            headers: vec![("X-Test".to_owned(), "header-sentinel".to_owned())],
            body: Zeroizing::new(b"token-sentinel".to_vec()),
        };
        let rendered = format!("{response:?}");
        assert_eq!(
            rendered,
            "HttpResponse { status: 200, header_count: 1, body_len: 14 }"
        );
        assert!(!rendered.contains("token-sentinel"), "{rendered}");
        assert!(!rendered.contains("header-sentinel"), "{rendered}");
    }

    #[test]
    fn basic_authorization_header_is_a_zeroizing_buffer() {
        let request = FormRequest {
            url: "https://token.flex-odbc.test/token".to_owned(),
            fields: Vec::new(),
            basic_authorization: Some(Secret::new("Basic header-sentinel".to_owned())),
        };
        let headers: Vec<(Zeroizing<String>, Zeroizing<String>)> = form_request_headers(&request);
        let content_type = headers
            .iter()
            .find(|(name, _)| name.as_str() == "Content-Type")
            .expect("Content-Type header");
        assert_eq!(content_type.1.as_str(), "application/x-www-form-urlencoded");
        let authorization = headers
            .iter()
            .find(|(name, _)| name.as_str() == "Authorization")
            .expect("Authorization header");
        let value: &Zeroizing<String> = &authorization.1;
        assert_eq!(value.as_str(), "Basic header-sentinel");

        let request = FormRequest {
            url: "https://token.flex-odbc.test/token".to_owned(),
            fields: Vec::new(),
            basic_authorization: None,
        };
        let headers = form_request_headers(&request);
        assert!(
            headers
                .iter()
                .all(|(name, _)| name.as_str() != "Authorization"),
            "no Authorization header without Basic credentials"
        );
    }
}
