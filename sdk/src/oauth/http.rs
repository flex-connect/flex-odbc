//! The OAuth2 HTTP seam and its production WinHTTP implementation.
//!
//! The transport returns a status, headers, and a body. The production client
//! uses HTTPS, the Windows system trust store, and the system proxy (ADR 0009
//! decision 10 defers a custom CA or proxy key). It never logs a request or
//! response body, an `Authorization` header, a token, a code, a verifier, or a
//! state value (ADR 0009 decision 9).

use std::fmt;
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
