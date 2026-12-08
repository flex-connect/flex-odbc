//! The OAuth2 HTTP seam and its production WinHTTP implementation.
//!
//! The transport returns a status, headers, and a body. The production client
//! uses HTTPS, the Windows system trust store, and the system proxy (ADR 0009
//! decision 10 defers a custom CA or proxy key). It never logs a request or
//! response body, an `Authorization` header, a token, a code, a verifier, or a
//! state value (ADR 0009 decision 9).

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::secret::Secret;

/// One HTTP response. `body` is the raw bytes; callers parse it. The OAuth2
/// flows do not consume response headers, so the production transport leaves
/// `headers` empty; a scripted transport may populate it.
///
/// `Debug` prints only the status, header count, and body length: the body can
/// contain a token, so it is never printed.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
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

/// One form POST. The optional `Authorization` value carries RFC 6749 §2.3.1
/// HTTP Basic client authentication; the form fields carry everything else.
#[derive(Clone)]
pub(crate) struct FormRequest {
    pub url: String,
    pub fields: Vec<(String, String)>,
    pub basic_authorization: Option<Secret<String>>,
}

/// The HTTP seam. Tests inject a scripted transport; production uses
/// [`WinHttpTransport`].
pub(crate) trait HttpTransport: Send + Sync {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError>;

    fn post_form(
        &self,
        request: &FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError>;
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

/// Encode `fields` as `application/x-www-form-urlencoded`.
pub(crate) fn encode_form(fields: &[(String, String)]) -> String {
    let mut encoded = String::new();
    for (index, (name, value)) in fields.iter().enumerate() {
        if index != 0 {
            encoded.push('&');
        }
        encoded.push_str(&percent_encode(name));
        encoded.push('=');
        encoded.push_str(&percent_encode(value));
    }
    encoded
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
}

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
}

/// One request the [`ScriptedTransport`] observed.
///
/// It records the endpoint and only the non-secret form fields. A secret field
/// (`code`, `code_verifier`, `refresh_token`, `client_secret`, an access token,
/// or a password) is kept by name in `secret_fields` so its presence is
/// observable without storing its value. A Basic `Authorization` value is
/// likewise reduced to whether it was present, so no credential is exposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedHttpRequest {
    pub method: &'static str,
    pub url: String,
    pub fields: Vec<(String, String)>,
    /// The names of secret form fields, without their values.
    pub secret_fields: Vec<String>,
    pub has_basic_authorization: bool,
}

/// A form field whose value must never be stored or printed.
fn is_secret_form_field(name: &str) -> bool {
    matches!(
        name,
        "code"
            | "code_verifier"
            | "refresh_token"
            | "client_secret"
            | "access_token"
            | "id_token"
            | "password"
    )
}

impl RecordedHttpRequest {
    fn from_form(request: &FormRequest) -> Self {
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
    token: TokenMode,
    requests: Mutex<Vec<RecordedHttpRequest>>,
    replies: Mutex<u64>,
}

impl Default for ScriptedTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedTransport {
    /// A transport whose discovery and token responses both succeed.
    pub fn new() -> Self {
        Self {
            discovery: DiscoveryMode::Success,
            token: TokenMode::Success,
            requests: Mutex::new(Vec::new()),
            replies: Mutex::new(0),
        }
    }

    /// Set the discovery response mode.
    pub fn discovery(mut self, mode: DiscoveryMode) -> Self {
        self.discovery = mode;
        self
    }

    /// Set the token response mode.
    pub fn token(mut self, mode: TokenMode) -> Self {
        self.token = mode;
        self
    }

    /// Every request this transport observed, in order.
    pub fn requests(&self) -> Vec<RecordedHttpRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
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
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request);
    }

    fn next_reply(&self) -> u64 {
        let mut replies = self
            .replies
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *replies += 1;
        *replies
    }

    fn discovery_response(&self, url: &str) -> Result<HttpResponse, HttpError> {
        let issuer = url
            .strip_suffix("/.well-known/openid-configuration")
            .unwrap_or(url);
        let (status, body) = match self.discovery {
            DiscoveryMode::Success => (
                200,
                serde_json::json!({
                    "issuer": issuer,
                    "authorization_endpoint": "https://authorize.flex-odbc.test/authorize",
                    "token_endpoint": "https://token.flex-odbc.test/token",
                })
                .to_string()
                .into_bytes(),
            ),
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
            body,
        })
    }

    fn token_response(&self, _request: &FormRequest) -> Result<HttpResponse, HttpError> {
        match self.token {
            TokenMode::Success | TokenMode::RotatedRefresh => {
                let reply = self.next_reply();
                let mut body = serde_json::json!({
                    "access_token": format!("scripted-access-{reply}"),
                    "token_type": "Bearer",
                    "expires_in": 3600,
                });
                if self.token == TokenMode::RotatedRefresh {
                    body["refresh_token"] =
                        serde_json::Value::String(format!("scripted-refresh-{reply}"));
                }
                Ok(HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: body.to_string().into_bytes(),
                })
            }
            TokenMode::InvalidGrant => Ok(HttpResponse {
                status: 400,
                headers: Vec::new(),
                body: br#"{"error":"invalid_grant"}"#.to_vec(),
            }),
            TokenMode::AccessDenied => Ok(HttpResponse {
                status: 400,
                headers: Vec::new(),
                body: br#"{"error":"access_denied"}"#.to_vec(),
            }),
            TokenMode::NonBearerType => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: br#"{"access_token":"scripted-access","token_type":"mac"}"#.to_vec(),
            }),
            TokenMode::MalformedToken => Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: b"not JSON".to_vec(),
            }),
            TokenMode::Timeout => Err(HttpError::new(
                "the scripted token request exceeded its deadline",
            )),
        }
    }
}

impl HttpTransport for ScriptedTransport {
    fn get_json(&self, url: &str, _timeout: Duration) -> Result<HttpResponse, HttpError> {
        self.record(RecordedHttpRequest {
            method: "GET",
            url: url.to_owned(),
            fields: Vec::new(),
            secret_fields: Vec::new(),
            has_basic_authorization: false,
        });
        self.discovery_response(url)
    }

    fn post_form(
        &self,
        request: &FormRequest,
        _timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        self.record(RecordedHttpRequest::from_form(request));
        self.token_response(request)
    }
}

impl HttpTransport for Arc<ScriptedTransport> {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        (**self).get_json(url, timeout)
    }

    fn post_form(
        &self,
        request: &FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        (**self).post_form(request, timeout)
    }
}

/// Test seam: the scripted OIDC server the OAuth2 engine uses instead of the
/// production transport. Production never installs one.
static SCRIPTED_TRANSPORT: Mutex<Option<Arc<ScriptedTransport>>> = Mutex::new(None);

/// Install a scripted transport for the next connect and return a handle the
/// caller keeps to inspect what it recorded.
pub fn install_scripted_transport(transport: ScriptedTransport) -> Arc<ScriptedTransport> {
    let transport = Arc::new(transport);
    *SCRIPTED_TRANSPORT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&transport));
    transport
}

/// Remove and return the installed scripted transport, if any.
pub fn take_scripted_transport() -> Option<Arc<ScriptedTransport>> {
    SCRIPTED_TRANSPORT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// The transport the engine uses: the installed scripted transport in tests,
/// otherwise the production WinHTTP client.
pub(crate) fn transport() -> Box<dyn HttpTransport> {
    let scripted = SCRIPTED_TRANSPORT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    match scripted {
        Some(transport) => Box::new(transport),
        None => Box::new(WinHttpTransport),
    }
}

/// The production transport: a fresh WinHTTP session per request, delegated to
/// the platform helper.
#[cfg(windows)]
pub(crate) struct WinHttpTransport;

#[cfg(windows)]
impl HttpTransport for WinHttpTransport {
    fn get_json(&self, url: &str, timeout: Duration) -> Result<HttpResponse, HttpError> {
        let response = crate::platform::winhttp::https_request("GET", url, &[], None, timeout)
            .map_err(|error| HttpError::new(error.message))?;
        Ok(HttpResponse {
            status: response.status,
            headers: response.headers,
            body: response.body,
        })
    }

    fn post_form(
        &self,
        request: &FormRequest,
        timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        let body = encode_form(&request.fields);
        let mut headers = vec![(
            "Content-Type".to_owned(),
            "application/x-www-form-urlencoded".to_owned(),
        )];
        if let Some(authorization) = &request.basic_authorization {
            headers.push(("Authorization".to_owned(), authorization.expose().clone()));
        }
        let response = crate::platform::winhttp::https_request(
            "POST",
            &request.url,
            &headers,
            Some(body.as_bytes()),
            timeout,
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
pub(crate) struct WinHttpTransport;

#[cfg(not(windows))]
impl HttpTransport for WinHttpTransport {
    fn get_json(&self, _url: &str, _timeout: Duration) -> Result<HttpResponse, HttpError> {
        Err(HttpError::new("the OAuth2 HTTP client requires Windows"))
    }

    fn post_form(
        &self,
        _request: &FormRequest,
        _timeout: Duration,
    ) -> Result<HttpResponse, HttpError> {
        Err(HttpError::new("the OAuth2 HTTP client requires Windows"))
    }
}
