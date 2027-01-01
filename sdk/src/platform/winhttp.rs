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
//! and refresh; tests substitute the scripted transport. Every item is reached
//! from production or test code, so the module needs no `dead_code` allow; an
//! item reached only from the test module would take a scoped
//! `#[allow(dead_code)]`.

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_PROXY, WINHTTP_PROXY_INFO,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};

use zeroize::Zeroizing;

use crate::http_policy::{ExchangeCancel, HttpPolicy, ProxyPolicy};

/// The largest response body the helper buffers.
const MAX_BODY: usize = 1024 * 1024;

/// One blocking HTTPS response. Response headers are not consumed by the
/// OAuth2 flows, so `headers` is empty. `body` is a zeroizing buffer so a
/// response carrying a token is wiped when the response drops.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HttpsResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Zeroizing<Vec<u8>>,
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

/// The polling interval a watchdog uses to observe a host-side cancel window.
const CANCEL_POLL: Duration = Duration::from_millis(10);

/// Perform one blocking HTTPS request under `policy`.
///
/// `method` is the HTTP verb, `headers` are request headers, and `body` is the
/// optional payload. Only `https` URLs are accepted.
///
/// `timeout` is one whole-exchange deadline: a watchdog closes the request
/// handle when it passes, so resolution, connection, send, and receive cannot
/// each consume the value and sum to roughly four times it. `cancel` is the
/// host-side cancellation window the same watchdog observes; a signalled
/// window closes the request as well (ARC007).
#[allow(clippy::too_many_lines)]
pub(crate) fn https_request(
    method: &str,
    url: &str,
    headers: &[(Zeroizing<String>, Zeroizing<String>)],
    body: Option<&[u8]>,
    policy: &HttpPolicy,
    timeout: Duration,
    cancel: Option<&dyn ExchangeCancel>,
) -> Result<HttpsResponse, HttpsError> {
    let deadline = Instant::now() + timeout;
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

    set_remaining_timeouts(session.raw(), deadline);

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
    disable_redirects(request.raw())?;

    let (_header_text, header_wide) = encode_header_buffers(headers);
    let (header_pointer, header_length) = if header_wide.len() > 1 {
        (header_wide.as_ptr(), (header_wide.len() - 1) as u32)
    } else {
        (ptr::null(), 0)
    };
    let (body_pointer, body_length) = match body {
        Some(bytes) => (bytes.as_ptr() as *const c_void, bytes.len() as u32),
        None => (ptr::null(), 0),
    };
    let request_handle = request.shared();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    // The watchdog is scoped to this call: it borrows the cancellation
    // window and is always joined before the request handle closes, so a late
    // close can never race the next operation.
    let result = std::thread::scope(|scope| {
        let watchdog_request = Arc::clone(&request_handle);
        scope.spawn(move || watchdog(&watchdog_request, deadline, cancel, &stop_rx));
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
            stop_tx.send(()).unwrap_or(());
            return Err(last_error("sending the request"));
        }

        set_remaining_timeouts(session.raw(), deadline);
        // SAFETY: the request is live.
        let received = unsafe { WinHttpReceiveResponse(request.raw(), ptr::null_mut()) };
        if received == 0 {
            stop_tx.send(()).unwrap_or(());
            return Err(last_error("receiving the response"));
        }
        // The watchdog may have closed the request handle between the receive
        // returning and this point. Never query or read a closed handle.
        if request_handle.aborted() {
            stop_tx.send(()).unwrap_or(());
            return Err(HttpsError::new(
                "the request exceeded its whole-exchange deadline or was canceled",
            ));
        }

        let status = query_status(request.raw())?;
        set_remaining_timeouts(session.raw(), deadline);
        let body = read_body(request.raw())?;
        stop_tx.send(()).unwrap_or(());
        Ok(HttpsResponse {
            status,
            headers: Vec::new(),
            body,
        })
    });
    if request_handle.aborted() {
        return Err(HttpsError::new(
            "the request exceeded its whole-exchange deadline or was canceled",
        ));
    }
    result
}

/// Build the `\r\n`-joined header text and its NUL-terminated UTF-16 form.
///
/// Both buffers are zeroizing so a Basic `Authorization` header copy is wiped
/// when they drop after the request.
fn encode_header_buffers(
    headers: &[(Zeroizing<String>, Zeroizing<String>)],
) -> (Zeroizing<String>, Zeroizing<Vec<u16>>) {
    let mut text = Zeroizing::new(String::new());
    for (name, value) in headers {
        text.push_str(name.as_str());
        text.push_str(": ");
        text.push_str(value.as_str());
        text.push_str("\r\n");
    }
    let wide = Zeroizing::new(wide(text.as_str()));
    (text, wide)
}

/// Run one watchdog until the main thread finishes, the deadline passes, or
/// the host-side cancel window is signalled. Closing the request handle is the
/// documented way to abort a synchronous WinHTTP call.
fn watchdog(
    request: &Arc<AbortableRequest>,
    deadline: Instant,
    cancel: Option<&dyn ExchangeCancel>,
    stop: &mpsc::Receiver<()>,
) {
    loop {
        let now = Instant::now();
        if now >= deadline {
            request.abort();
            return;
        }
        let slice = (deadline - now).min(CANCEL_POLL);
        match stop.recv_timeout(slice) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancel.is_some_and(|window| window.is_cancelled()) {
                    request.abort();
                    return;
                }
            }
        }
    }
}

/// Disable WinHTTP's automatic redirect following on `request`.
///
/// A 30x is returned to the caller instead of being followed, so a redirect
/// target is never contacted and no request body is re-sent.
fn disable_redirects(request: *mut c_void) -> Result<(), HttpsError> {
    disable_redirects_with(request, |handle, option, value, length| {
        // SAFETY: `handle` is a live WinHTTP request handle and `value` points
        // at a `u32` constant for the duration of the call.
        unsafe { WinHttpSetOption(handle, option, value, length) }
    })
}

fn disable_redirects_with(
    request: *mut c_void,
    set_option: impl FnOnce(*mut c_void, u32, *const c_void, u32) -> i32,
) -> Result<(), HttpsError> {
    let value = WINHTTP_DISABLE_REDIRECTS;
    let configured = set_option(
        request,
        WINHTTP_OPTION_DISABLE_FEATURE,
        &value as *const u32 as *const c_void,
        size_of::<u32>() as u32,
    );
    if configured == 0 {
        return Err(last_error("disabling redirects"));
    }
    Ok(())
}

/// Re-arm the four WinHTTP phase timeouts to the time left in the one
/// whole-exchange deadline, so no phase can outlive it even before the
/// watchdog fires.
fn set_remaining_timeouts(session: *mut c_void, deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let millis = timeout_ms(remaining.max(Duration::from_millis(1)));
    // SAFETY: `session` is a live session handle.
    unsafe { WinHttpSetTimeouts(session, millis, millis, millis, millis) };
}

/// A WinHTTP handle closed exactly once, possibly by a watchdog thread.
struct Handle(Arc<AbortableRequest>);

/// A raw WinHTTP handle shared with the abort watchdog.
struct AbortableRequest {
    raw: *mut c_void,
    closed: AtomicBool,
    aborted: AtomicBool,
}

// SAFETY: `raw` is an opaque WinHTTP handle. WinHTTP documents closing a
// request handle from another thread as the way to cancel a synchronous call,
// and the `closed` swap below makes the close happen exactly once.
unsafe impl Send for AbortableRequest {}
// SAFETY: `AbortableRequest` holds no thread-affine state; the handle is only
// used by the exactly-once close and the watchdog's abort, so sharing the
// reference across the two threads is sound.
unsafe impl Sync for AbortableRequest {}

impl AbortableRequest {
    /// Close the handle unless it is already closed.
    fn close(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            // SAFETY: the handle is live until this first close.
            unsafe { WinHttpCloseHandle(self.raw) };
        }
    }

    /// Close the handle on behalf of the watchdog, recording the abort.
    fn abort(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            self.aborted.store(true, Ordering::SeqCst);
            // SAFETY: the handle is live until this first close.
            unsafe { WinHttpCloseHandle(self.raw) };
        }
    }

    fn aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }
}

impl Handle {
    fn new(raw: *mut c_void, action: &str) -> Result<Self, HttpsError> {
        if raw.is_null() {
            Err(last_error(action))
        } else {
            Ok(Self(Arc::new(AbortableRequest {
                raw,
                closed: AtomicBool::new(false),
                aborted: AtomicBool::new(false),
            })))
        }
    }

    fn raw(&self) -> *mut c_void {
        self.0.raw
    }

    fn shared(&self) -> Arc<AbortableRequest> {
        Arc::clone(&self.0)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.close();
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

fn read_body(request: *mut c_void) -> Result<Zeroizing<Vec<u8>>, HttpsError> {
    let mut body = Zeroizing::new(Vec::new());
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

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

    use super::*;
    use crate::oauth::http::TlsPolicy;
    use crate::sync::MutexExt;

    /// A scripted host-side cancel window.
    struct Window(AtomicBool);

    impl ExchangeCancel for Window {
        fn is_cancelled(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }

        fn wait_timeout(&self, _: Duration) -> bool {
            self.is_cancelled()
        }
    }

    /// A loopback "proxy" that never answers the CONNECT, or answers after
    /// `answer_after` and then never answers the TLS handshake. Either way the
    /// client blocks inside WinHTTP with no real network or TLS.
    fn stalling_proxy(answer_after: Option<Duration>) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the loopback proxy");
        let port = listener.local_addr().expect("proxy address").port();
        let server = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            drop(stream.set_read_timeout(Some(Duration::from_secs(5))));
            let mut buffer = [0_u8; 4096];
            drop(stream.read(&mut buffer));
            if let Some(delay) = answer_after {
                std::thread::sleep(delay);
                drop(stream.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n"));
                // Consume the TLS client hello and never reply.
                drop(stream.read(&mut buffer));
            }
            // Hold the connection until the client aborts.
            let mut sink = [0_u8; 1024];
            while let Ok(read) = stream.read(&mut sink) {
                if read == 0 {
                    break;
                }
            }
        });
        (port, server)
    }

    fn policy(port: u16) -> HttpPolicy {
        HttpPolicy {
            tls: TlsPolicy::System,
            proxy: ProxyPolicy::Explicit {
                host: "127.0.0.1".to_owned(),
                port,
            },
        }
    }

    #[test]
    fn winhttp_sets_disable_redirects_before_send() {
        let request = 0x1234_usize as *mut c_void;
        let mut observed: Option<(usize, u32, u32, u32)> = None;
        disable_redirects_with(request, |handle, option, value, length| {
            // SAFETY: `value` is the helper's live `u32` option value.
            let value = unsafe { *(value as *const u32) };
            observed = Some((handle as usize, option, value, length));
            1
        })
        .expect("the option step succeeds");
        assert_eq!(
            observed,
            Some((
                request as usize,
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_REDIRECTS,
                size_of::<u32>() as u32,
            ))
        );

        let error = disable_redirects_with(request, |_, _, _, _| 0)
            .expect_err("a zero return is a transport failure");
        assert!(
            error.message.contains("disabling redirects"),
            "{}",
            error.message
        );
    }

    #[test]
    fn one_configured_deadline_bounds_the_host_side_exchange() {
        // A stalled exchange returns at roughly one configured deadline, not
        // four per-phase bounds. At the per-phase code the same stall could
        // consume roughly four 500 ms phases (~2 s); the one-deadline result
        // stays under 1.5 s with slack for a loaded parallel gate.
        let (port, server) = stalling_proxy(None);
        let started = Instant::now();
        let error = https_request(
            "POST",
            "https://token.flex-odbc.test/token",
            &[],
            Some(b"grant_type=refresh_token"),
            &policy(port),
            Duration::from_millis(500),
            None,
        )
        .expect_err("a stalled exchange has no response");
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(400) && elapsed < Duration::from_millis(1500),
            "one deadline bounds the exchange, took {elapsed:?}"
        );
        assert!(error.message.contains("deadline"), "{}", error.message);
        drop(server);

        // A proxy that answers CONNECT inside the deadline and then stalls the
        // TLS handshake would consume two phase bounds at the per-phase code
        // (~1000 ms CONNECT + 1200 ms TLS = ~2200 ms). The one deadline closes
        // the request at ~1200 ms; the < 1800 ms bound leaves ~600 ms of slack
        // while still failing the ~2200 ms per-phase result.
        let (port, server) = stalling_proxy(Some(Duration::from_millis(1000)));
        let started = Instant::now();
        let error = https_request(
            "POST",
            "https://token.flex-odbc.test/token",
            &[],
            Some(b"grant_type=refresh_token"),
            &policy(port),
            Duration::from_millis(1200),
            None,
        )
        .expect_err("the TLS handshake stalls");
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(1000) && elapsed < Duration::from_millis(1800),
            "phase bounds cannot sum past the one deadline, took {elapsed:?}"
        );
        assert!(error.message.contains("deadline"), "{}", error.message);
        drop(server);

        // A signalled host-side window aborts the blocking request long before
        // a large configured deadline.
        let (port, server) = stalling_proxy(None);
        let window = Window(AtomicBool::new(false));
        let started = Instant::now();
        let error = std::thread::scope(|scope| {
            let flag = &window.0;
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                flag.store(true, Ordering::SeqCst);
            });
            https_request(
                "POST",
                "https://token.flex-odbc.test/token",
                &[],
                Some(b"grant_type=refresh_token"),
                &policy(port),
                Duration::from_secs(30),
                Some(&window),
            )
            .expect_err("a canceled exchange has no response")
        });
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "a cancel aborts the blocking request, took {elapsed:?}"
        );
        assert!(error.message.contains("canceled"), "{}", error.message);
        drop(server);
    }

    #[cfg(windows)]
    #[test]
    fn https_response_body_is_a_zeroizing_buffer() {
        let response = HttpsResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(b"token-sentinel".to_vec()),
        };
        let body: &Zeroizing<Vec<u8>> = &response.body;
        assert_eq!(body.as_slice(), b"token-sentinel");
    }

    #[cfg(windows)]
    #[test]
    fn https_response_debug_prints_only_status_header_count_and_body_length() {
        let response = HttpsResponse {
            status: 200,
            headers: vec![("X-Test".to_owned(), "header-sentinel".to_owned())],
            body: Zeroizing::new(b"token-sentinel".to_vec()),
        };
        let rendered = format!("{response:?}");
        assert_eq!(
            rendered,
            "HttpsResponse { status: 200, header_count: 1, body_len: 14 }"
        );
        assert!(!rendered.contains("token-sentinel"), "{rendered}");
        assert!(!rendered.contains("header-sentinel"), "{rendered}");
    }

    #[cfg(windows)]
    #[test]
    fn winhttp_header_buffers_are_zeroizing() {
        let headers = vec![(
            Zeroizing::new("Authorization".to_owned()),
            Zeroizing::new("Basic header-sentinel".to_owned()),
        )];
        let (text, wide): (Zeroizing<String>, Zeroizing<Vec<u16>>) =
            encode_header_buffers(&headers);
        assert_eq!(text.as_str(), "Authorization: Basic header-sentinel\r\n");
        let expected: Vec<u16> = "Authorization: Basic header-sentinel\r\n"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        assert_eq!(wide.as_slice(), expected.as_slice());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "GH-runner-only real-TLS tier; run with FLEX_ODBC_REAL_TLS=1 and --ignored"]
    #[allow(clippy::too_many_lines)]
    fn winhttp_does_not_follow_a_307() {
        if std::env::var("FLEX_ODBC_REAL_TLS").ok().as_deref() != Some("1") {
            return;
        }

        let (ca_der, leaf_der, leaf_key) = mint_loopback_identity();
        let ca = TestCa::install(&ca_der);
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the loopback HTTPS listener");
        let port = listener.local_addr().expect("listener address").port();
        let config = server_config(leaf_der, leaf_key);
        let state = Arc::new(ListenerState::new());
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn_https_listener(
            listener,
            port,
            config,
            Arc::clone(&state),
            Arc::clone(&stop),
        );
        let mut fixture = RealTlsFixture {
            stop,
            thread: Some(thread),
            _ca: ca,
        };

        let policy = HttpPolicy {
            tls: TlsPolicy::System,
            proxy: ProxyPolicy::None,
        };
        let sentinel = b"redirect-307-body-sentinel";
        let body = b"grant_type=refresh_token&code=redirect-307-body-sentinel";
        let response = https_request(
            "POST",
            &format!("https://127.0.0.1:{port}/first"),
            &[(
                Zeroizing::new("Content-Type".to_owned()),
                Zeroizing::new("application/x-www-form-urlencoded".to_owned()),
            )],
            Some(body),
            &policy,
            Duration::from_secs(15),
            None,
        )
        .expect("the production https_request completes against the loopback listener");
        assert_eq!(response.status, 307, "the 307 is returned, not followed");

        fixture.stop();
        let requests = state.requests.lock_recover();
        assert_eq!(
            requests.len(),
            1,
            "the listener accepted exactly one request"
        );
        assert_eq!(requests[0].path, "/first", "the request path is unchanged");
        assert!(
            requests.iter().all(|request| request.path != "/second"),
            "no request reached the redirect target"
        );
        let occurrences: usize = requests
            .iter()
            .map(|request| count_occurrences(&request.body, sentinel))
            .sum();
        assert_eq!(occurrences, 1, "the body sentinel was sent exactly once");
    }

    #[cfg(windows)]
    #[derive(Default)]
    struct ListenerState {
        requests: std::sync::Mutex<Vec<RecordedRequest>>,
    }

    #[cfg(windows)]
    impl ListenerState {
        fn new() -> Self {
            Self::default()
        }

        fn record(&self, request: RecordedRequest) {
            self.requests.lock_recover().push(request);
        }
    }

    #[cfg(windows)]
    struct RecordedRequest {
        path: String,
        body: Vec<u8>,
    }

    /// The temporary CA installed in `Cert:\LocalMachine\Root`; dropping it
    /// removes the exact thumbprint it added.
    #[cfg(windows)]
    struct TestCa {
        _directory: tempfile::TempDir,
        thumbprint: String,
    }

    #[cfg(windows)]
    impl TestCa {
        fn install(ca_der: &[u8]) -> Self {
            let directory = tempfile::tempdir().expect("create a temporary CA directory");
            let path = directory.path().join("flex-odbc-real-tls-ca.cer");
            std::fs::write(&path, ca_der).expect("write the test CA certificate");
            let thumbprint = ca_thumbprint(&path);
            let output = std::process::Command::new("certutil")
                .args(["-addstore", "-f", "Root"])
                .arg(&path)
                .output()
                .expect("run certutil -addstore");
            assert!(
                output.status.success(),
                "certutil -addstore failed: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            Self {
                _directory: directory,
                thumbprint,
            }
        }
    }

    #[cfg(windows)]
    impl Drop for TestCa {
        fn drop(&mut self) {
            match std::process::Command::new("certutil")
                .args(["-delstore", "Root", &self.thumbprint])
                .output()
            {
                Ok(output) if output.status.success() => {}
                Ok(output) => eprintln!(
                    "warning: removing the test CA {} failed: {}",
                    self.thumbprint,
                    String::from_utf8_lossy(&output.stderr)
                ),
                Err(error) => {
                    eprintln!("warning: running certutil -delstore failed: {error}");
                }
            }
        }
    }

    #[cfg(windows)]
    fn ca_thumbprint(path: &std::path::Path) -> String {
        let output = std::process::Command::new("certutil")
            .arg("-hashfile")
            .arg(path)
            .arg("SHA1")
            .output()
            .expect("run certutil -hashfile");
        assert!(
            output.status.success(),
            "certutil -hashfile failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        text.lines()
            .find_map(|line| {
                let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
                (compact.len() == 40 && compact.chars().all(|c| c.is_ascii_hexdigit()))
                    .then_some(compact.to_ascii_uppercase())
            })
            .expect("certutil -hashfile printed the SHA-1 thumbprint")
    }

    #[cfg(windows)]
    fn mint_loopback_identity() -> (Vec<u8>, CertificateDer<'static>, PrivateKeyDer<'static>) {
        let mut unique = [0_u8; 8];
        getrandom::fill(&mut unique).expect("generate a unique test CA name");
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut suffix = String::with_capacity(16);
        for byte in unique {
            suffix.push(HEX[(byte >> 4) as usize] as char);
            suffix.push(HEX[(byte & 0x0f) as usize] as char);
        }

        let mut ca_params = rcgen::CertificateParams::new(Vec::new())
            .expect("prepare the test CA certificate parameters");
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca_params.key_usages = vec![
            rcgen::KeyUsagePurpose::KeyCertSign,
            rcgen::KeyUsagePurpose::CrlSign,
        ];
        ca_params.distinguished_name.push(
            rcgen::DnType::CommonName,
            format!("flex-odbc real-TLS test CA {suffix}"),
        );
        let ca_key = rcgen::KeyPair::generate().expect("generate the test CA key");
        let ca = rcgen::CertifiedIssuer::self_signed(ca_params, ca_key)
            .expect("mint the test CA certificate");

        let mut leaf_params =
            rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
                .expect("prepare the test leaf certificate parameters");
        leaf_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "localhost");
        leaf_params.key_usages = vec![
            rcgen::KeyUsagePurpose::DigitalSignature,
            rcgen::KeyUsagePurpose::KeyEncipherment,
        ];
        leaf_params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        let leaf_key = rcgen::KeyPair::generate().expect("generate the test leaf key");
        let leaf = leaf_params
            .signed_by(&leaf_key, &ca)
            .expect("mint the test leaf certificate");
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
        (ca.der().to_vec(), leaf.der().clone(), key)
    }

    #[cfg(windows)]
    #[allow(deprecated)]
    fn server_config(
        certificate: CertificateDer<'static>,
        key: PrivateKeyDer<'static>,
    ) -> Arc<rustls::ServerConfig> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("the ring provider supports the default protocol versions")
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key)
            .expect("the test leaf certificate and key form a server identity");
        Arc::new(config)
    }

    #[cfg(windows)]
    fn spawn_https_listener(
        listener: TcpListener,
        port: u16,
        config: Arc<rustls::ServerConfig>,
        state: Arc<ListenerState>,
        stop: Arc<AtomicBool>,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            listener
                .set_nonblocking(true)
                .expect("the loopback listener is nonblocking");
            let deadline = Instant::now() + Duration::from_secs(20);
            while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                match listener.accept() {
                    Ok((stream, _)) => serve_https_connection(stream, port, &config, &state),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        })
    }

    #[cfg(windows)]
    fn serve_https_connection(
        stream: std::net::TcpStream,
        port: u16,
        config: &Arc<rustls::ServerConfig>,
        state: &ListenerState,
    ) {
        drop(stream.set_nonblocking(false));
        drop(stream.set_read_timeout(Some(Duration::from_secs(5))));
        drop(stream.set_write_timeout(Some(Duration::from_secs(5))));
        let Ok(connection) = rustls::ServerConnection::new(Arc::clone(config)) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(connection, stream);
        let Ok(request) = read_request(&mut tls) else {
            return;
        };
        let is_redirect_target = request.path == "/second";
        state.record(request);
        let response = if is_redirect_target {
            "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
        } else {
            format!(
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: https://127.0.0.1:{port}/second\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
        };
        drop(tls.write_all(response.as_bytes()));
        drop(tls.flush());
    }

    #[cfg(windows)]
    fn read_request(stream: &mut impl Read) -> std::io::Result<RecordedRequest> {
        const MAX_HEADER: usize = 16 * 1024;
        const MAX_BODY: usize = 64 * 1024;
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 1024];
        let header_end = loop {
            if let Some(index) = find_subslice(&buffer, b"\r\n\r\n") {
                break index + 4;
            }
            if buffer.len() >= MAX_HEADER {
                return Err(std::io::Error::other("request headers are too large"));
            }
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "request headers are incomplete",
                ));
            }
            buffer.extend_from_slice(&chunk[..read]);
        };
        let header = std::str::from_utf8(&buffer[..header_end])
            .map_err(|_| std::io::Error::other("request headers are not UTF-8"))?;
        let mut lines = header.split("\r\n");
        let request_line = lines.next().unwrap_or_default();
        let mut parts = request_line.split_whitespace();
        let _method = parts.next();
        let path = parts
            .next()
            .ok_or_else(|| std::io::Error::other("request line has no target"))?
            .to_owned();
        let mut content_length = 0_usize;
        for line in lines {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                content_length = value
                    .trim()
                    .parse()
                    .map_err(|_| std::io::Error::other("invalid Content-Length"))?;
            }
        }
        if content_length > MAX_BODY {
            return Err(std::io::Error::other("request body is too large"));
        }
        let mut body = buffer[header_end..].to_vec();
        while body.len() < content_length {
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "request body is incomplete",
                ));
            }
            body.extend_from_slice(&chunk[..read]);
        }
        body.truncate(content_length);
        Ok(RecordedRequest { path, body })
    }

    #[cfg(windows)]
    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    #[cfg(windows)]
    fn count_occurrences(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .filter(|window| *window == needle)
            .count()
    }

    /// The loopback HTTPS listener plus its installed test CA. Dropping it
    /// stops and joins the listener thread, then removes the CA.
    #[cfg(windows)]
    struct RealTlsFixture {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
        _ca: TestCa,
    }

    #[cfg(windows)]
    impl RealTlsFixture {
        fn stop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                drop(thread.join());
            }
        }
    }

    #[cfg(windows)]
    impl Drop for RealTlsFixture {
        fn drop(&mut self) {
            self.stop();
        }
    }
}
