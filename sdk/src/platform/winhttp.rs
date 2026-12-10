//! Blocking HTTPS requests over WinHTTP (Win32 FFI).
//!
//! All WinHTTP FFI lives in `platform` so the OAuth2 layer holds no Win32
//! calls. The helper performs one request under the supplied [`HttpPolicy`]:
//! the system proxy, a direct connection, or one explicit plaintext proxy. It
//! never prints a request or response body.
//!
//! WinHTTP validates the endpoint through the Windows system trust store,
//! which is the only trust source; there is no custom-root path.
//!
//! The OAuth2 connect path uses this helper for discovery, the token exchange,
//! and refresh; tests substitute the scripted transport. `dead_code` is allowed
//! so the module still compiles when a test build does not reach every item.

#![allow(dead_code)]

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;
use std::ptr;
use std::time::Duration;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_PROXY, WINHTTP_PROXY_INFO,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};

use crate::oauth::http::{HttpPolicy, ProxyPolicy};

/// The largest response body the helper buffers.
const MAX_BODY: usize = 1024 * 1024;

/// One blocking HTTPS response. Response headers are not consumed by the
/// OAuth2 flows, so `headers` is empty.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HttpsResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl fmt::Debug for HttpsResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpsResponse")
            .field("status", &self.status)
            .field("header_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// A request failure. The message names the action and a Windows error code;
/// it never contains request or response material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpsError {
    pub message: String,
}

impl HttpsError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Perform one blocking HTTPS request under `policy`.
///
/// `method` is the HTTP verb, `headers` are request headers, and `body` is the
/// optional payload. Only `https` URLs are accepted.
pub(crate) fn https_request(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    policy: &HttpPolicy,
    timeout: Duration,
) -> Result<HttpsResponse, HttpsError> {
    let access_type = match &policy.proxy {
        ProxyPolicy::System => WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        ProxyPolicy::None | ProxyPolicy::Explicit { .. } => WINHTTP_ACCESS_TYPE_NO_PROXY,
    };

    let parsed = parse_https_url(url)?;
    let agent = wide("flex-odbc-oauth2");
    // SAFETY: `agent` is a NUL-terminated wide string; the remaining arguments
    // are documented constants or null defaults.
    let session = Handle::new(
        unsafe { WinHttpOpen(agent.as_ptr(), access_type, ptr::null(), ptr::null(), 0) },
        "opening a WinHTTP session",
    )?;

    // Keep the proxy string alive until the request completes; WinHTTP may
    // retain it for the session's lifetime.
    let mut proxy_text = match &policy.proxy {
        ProxyPolicy::Explicit { host, port } => Some(wide(&proxy_authority(host, *port))),
        ProxyPolicy::System | ProxyPolicy::None => None,
    };
    if let Some(text) = proxy_text.as_mut() {
        let info = WINHTTP_PROXY_INFO {
            dwAccessType: WINHTTP_ACCESS_TYPE_NAMED_PROXY,
            lpszProxy: text.as_mut_ptr(),
            lpszProxyBypass: ptr::null_mut(),
        };
        // SAFETY: `session` is live and `info` points at `proxy_text`, which
        // outlives this call.
        let configured = unsafe {
            WinHttpSetOption(
                session.raw(),
                WINHTTP_OPTION_PROXY,
                &info as *const WINHTTP_PROXY_INFO as *const c_void,
                size_of::<WINHTTP_PROXY_INFO>() as u32,
            )
        };
        if configured == 0 {
            return Err(last_error("configuring the OAuth2 proxy"));
        }
    }

    let millis = timeout_ms(timeout);
    // SAFETY: `session` is a live session handle.
    unsafe { WinHttpSetTimeouts(session.raw(), millis, millis, millis, millis) };

    let host = wide(&parsed.host);
    // SAFETY: `session` is live and `host` is NUL-terminated.
    let connect = Handle::new(
        unsafe { WinHttpConnect(session.raw(), host.as_ptr(), parsed.port, 0) },
        "connecting to the endpoint",
    )?;

    let verb = wide(method);
    let path = wide(&parsed.path);
    let flags = if parsed.secure {
        WINHTTP_FLAG_SECURE
    } else {
        0
    };
    // SAFETY: `connect` is live and the verb and path are NUL-terminated.
    let request = Handle::new(
        unsafe {
            WinHttpOpenRequest(
                connect.raw(),
                verb.as_ptr(),
                path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
            )
        },
        "opening the request",
    )?;

    let mut header_text = String::new();
    for (name, value) in headers {
        header_text.push_str(name);
        header_text.push_str(": ");
        header_text.push_str(value);
        header_text.push_str("\r\n");
    }
    let header_text = wide(&header_text);
    let (header_pointer, header_length) = if header_text.len() > 1 {
        (header_text.as_ptr(), (header_text.len() - 1) as u32)
    } else {
        (ptr::null(), 0)
    };
    let (body_pointer, body_length) = match body {
        Some(bytes) => (bytes.as_ptr() as *const c_void, bytes.len() as u32),
        None => (ptr::null(), 0),
    };
    // SAFETY: the request is live; the body pointer is valid for
    // `body_length` bytes; the header string is NUL-terminated.
    let sent = unsafe {
        WinHttpSendRequest(
            request.raw(),
            header_pointer,
            header_length,
            body_pointer,
            body_length,
            body_length,
            0,
        )
    };
    if sent == 0 {
        return Err(last_error("sending the request"));
    }

    // SAFETY: the request is live.
    let received = unsafe { WinHttpReceiveResponse(request.raw(), ptr::null_mut()) };
    if received == 0 {
        return Err(last_error("receiving the response"));
    }

    let status = query_status(request.raw())?;
    let body = read_body(request.raw())?;
    Ok(HttpsResponse {
        status,
        headers: Vec::new(),
        body,
    })
}

/// A WinHTTP handle closed exactly once.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void, action: &str) -> Result<Self, HttpsError> {
        if raw.is_null() {
            Err(last_error(action))
        } else {
            Ok(Self(raw))
        }
    }

    fn raw(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was produced by a WinHttp* call and is closed once
        // here; the session owns no other outstanding references.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A WinHTTP proxy authority: IPv6 hosts are bracketed.
fn proxy_authority(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn last_error(action: &str) -> HttpsError {
    // SAFETY: GetLastError has no preconditions.
    let code = unsafe { GetLastError() };
    HttpsError::new(format!("{action} failed: Windows error {code}"))
}

fn timeout_ms(timeout: Duration) -> i32 {
    let millis = timeout.as_millis().clamp(1, i32::MAX as u128);
    millis as i32
}

fn query_status(request: *mut c_void) -> Result<u16, HttpsError> {
    let mut status: u32 = 0;
    let mut length = std::mem::size_of::<u32>() as u32;
    // SAFETY: the request is live; `status` is a u32 the API writes and
    // `length` describes it.
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut length,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(last_error("querying the response status"));
    }
    u16::try_from(status).map_err(|_| HttpsError::new("the response status is invalid"))
}

fn read_body(request: *mut c_void) -> Result<Vec<u8>, HttpsError> {
    let mut body = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let mut read: u32 = 0;
        // SAFETY: the request is live and `buffer` is writable for its length;
        // the API writes the byte count to `read`.
        let ok = unsafe {
            WinHttpReadData(
                request,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(last_error("reading the response body"));
        }
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..read as usize]);
        if body.len() > MAX_BODY {
            return Err(HttpsError::new("the response body is too large"));
        }
    }
    Ok(body)
}

struct ParsedUrl {
    host: String,
    port: u16,
    path: String,
    secure: bool,
}

fn parse_https_url(url: &str) -> Result<ParsedUrl, HttpsError> {
    if url
        .get(..8)
        .is_none_or(|prefix| !prefix.eq_ignore_ascii_case("https://"))
    {
        return Err(HttpsError::new("only https endpoints are supported"));
    }
    let rest = &url[8..];
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(HttpsError::new("the endpoint has no host"));
    }
    let (host, port) = split_authority(authority)?;
    Ok(ParsedUrl {
        host,
        port,
        path: path.to_owned(),
        secure: true,
    })
}

fn split_authority(authority: &str) -> Result<(String, u16), HttpsError> {
    if let Some(inner) = authority.strip_prefix('[') {
        let end = inner
            .find(']')
            .ok_or_else(|| HttpsError::new("the endpoint has an invalid IPv6 host"))?;
        let host = &inner[..end];
        let rest = &inner[end + 1..];
        let port = match rest.strip_prefix(':') {
            Some(port) => parse_port(port)?,
            None if rest.is_empty() => 443,
            None => return Err(HttpsError::new("the endpoint has an invalid authority")),
        };
        return Ok((host.to_owned(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => Ok((host.to_owned(), parse_port(port)?)),
        Some(_) => Err(HttpsError::new("the endpoint has an invalid authority")),
        None => Ok((authority.to_owned(), 443)),
    }
}

fn parse_port(port: &str) -> Result<u16, HttpsError> {
    let port = port
        .parse::<u16>()
        .map_err(|_| HttpsError::new("the endpoint has an invalid port"))?;
    if port == 0 {
        return Err(HttpsError::new("the endpoint has an invalid port"));
    }
    Ok(port)
}
