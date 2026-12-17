//! Interactive authorization-code consent: the loopback callback listener,
//! the consent timeout, and the completion-mode policy (ADR 0009 decision 7).
//!
//! The listener binds the loopback host named by `OAuth2RedirectUri` on the
//! configured port, or an ephemeral port when the port is `0` or absent. It
//! serves exactly one HTTP request, validates the callback `state`, returns a
//! minimal HTML page, and closes. The browser launch goes through
//! [`BrowserLauncher`] so tests drive the callback without a real browser.

use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use crate::oauth::browser::BrowserLauncher;
use crate::oauth::pkce;
use crate::oauth::{ConnectCancel, ConsentGrant, InteractiveConsent};
use crate::odbc::SQLUSMALLINT;
use crate::odbc::auth::AuthError;

/// How long the accept loop sleeps between non-blocking polls.
const POLL_INTERVAL: Duration = Duration::from_millis(5);
/// Upper bound on a single callback read and write.
const CALLBACK_IO_TIMEOUT: Duration = Duration::from_millis(500);
/// Largest callback request accepted.
const MAX_REQUEST_BYTES: usize = 16 * 1024;

const SUCCESS_PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Authorization complete</title></head><body><h1>Authorization complete</h1><p>You may close this window and return to the application.</p></body></html>";
const ERROR_PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Authorization failed</title></head><body><h1>Authorization failed</h1><p>You may close this window and return to the application.</p></body></html>";

/// Whether the connect call's completion mode permits interactive consent.
///
/// `SQL_DRIVER_NOPROMPT` never opens a browser; `SQL_DRIVER_PROMPT`,
/// `SQL_DRIVER_COMPLETE`, and `SQL_DRIVER_COMPLETE_REQUIRED` may.
pub(crate) fn interactive_allowed(completion: SQLUSMALLINT) -> bool {
    completion != crate::odbc::SQL_DRIVER_NOPROMPT
}

/// The loopback authorization-code consent.
pub(crate) struct LoopbackConsent<'a> {
    redirect_uri: String,
    timeout: Duration,
    launcher: &'a dyn BrowserLauncher,
    /// A DBC cancel signals this while the callback is awaited (ADR 0009 §11).
    cancel: Option<&'a ConnectCancel>,
}

impl<'a> LoopbackConsent<'a> {
    pub(crate) fn new(
        redirect_uri: impl Into<String>,
        timeout: Duration,
        launcher: &'a dyn BrowserLauncher,
        cancel: Option<&'a ConnectCancel>,
    ) -> Self {
        Self {
            redirect_uri: redirect_uri.into(),
            timeout,
            launcher,
            cancel,
        }
    }
}

impl InteractiveConsent for LoopbackConsent<'_> {
    fn authorize(
        &self,
        authorization_url: &str,
        state: &str,
        _verifier: &pkce::CodeVerifier,
    ) -> Result<ConsentGrant, AuthError> {
        let target = parse_redirect(&self.redirect_uri)?;
        let listener =
            TcpListener::bind(SocketAddr::new(target.bind_addr, target.port)).map_err(|error| {
                AuthError::protocol(format!(
                    "the OAuth2 loopback listener could not bind: {error}"
                ))
            })?;
        let bound_port = listener
            .local_addr()
            .map_err(|error| {
                AuthError::protocol(format!(
                    "the OAuth2 loopback listener has no local address: {error}"
                ))
            })?
            .port();
        listener.set_nonblocking(true).map_err(|error| {
            AuthError::protocol(format!(
                "the OAuth2 loopback listener could not become non-blocking: {error}"
            ))
        })?;

        // The authorization URL was built before the listener bound, so it
        // still carries the configured (usually ephemeral) redirect URI.
        let effective_redirect_uri = format!("http://{}:{bound_port}{}", target.host, target.path);
        let launch_url = rewrite_redirect_uri(authorization_url, &effective_redirect_uri);

        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let stop = Arc::clone(&stop);
            let expected_state = state.to_owned();
            let path = target.path.clone();
            thread::spawn(move || serve_one(listener, expected_state, path, stop, sender))
        };

        if let Err(error) = self.launcher.launch(&launch_url) {
            stop.store(true, Ordering::SeqCst);
            let _ = worker.join();
            return Err(error);
        }

        let result = wait_for_callback(&receiver, self.timeout, self.cancel);
        stop.store(true, Ordering::SeqCst);
        let _ = worker.join();
        result.map(|code| ConsentGrant {
            code,
            redirect_uri: effective_redirect_uri,
        })
    }
}

/// The custom-scheme authorization-code consent (ADR 0009 decision 12).
///
/// It prechecks the per-user registration, creates the one-shot named pipe,
/// launches the browser at the authorization URL unchanged (the configured
/// custom-scheme `redirect_uri` is sent verbatim), and waits for exactly one
/// forwarded callback.
pub(crate) struct CustomSchemeConsent<'a> {
    scheme: String,
    redirect_uri: String,
    timeout: Duration,
    launcher: &'a dyn BrowserLauncher,
    cancel: Option<&'a ConnectCancel>,
}

impl<'a> CustomSchemeConsent<'a> {
    pub(crate) fn new(
        scheme: impl Into<String>,
        redirect_uri: impl Into<String>,
        timeout: Duration,
        launcher: &'a dyn BrowserLauncher,
        cancel: Option<&'a ConnectCancel>,
    ) -> Self {
        Self {
            scheme: scheme.into(),
            redirect_uri: redirect_uri.into(),
            timeout,
            launcher,
            cancel,
        }
    }
}

impl InteractiveConsent for CustomSchemeConsent<'_> {
    fn authorize(
        &self,
        authorization_url: &str,
        state: &str,
        _verifier: &pkce::CodeVerifier,
    ) -> Result<ConsentGrant, AuthError> {
        // The precheck runs before any browser launch; a missing or foreign
        // registration is `IM001`.
        crate::oauth::scheme::check_registration(&self.scheme)?;

        let mut pipe =
            crate::oauth::scheme::CallbackPipe::create(&self.scheme, &self.redirect_uri, state)?;
        self.launcher.launch(authorization_url)?;
        let code = pipe.wait(self.timeout, self.cancel)?;
        Ok(ConsentGrant {
            code,
            redirect_uri: self.redirect_uri.clone(),
        })
    }
}

/// Wait for the loopback callback, the consent timeout, or a DBC cancel.
///
/// The wait is sliced at [`POLL_INTERVAL`] so a cancel wakes it promptly and
/// the follow-up join observes the worker's `stop` flag without blocking.
pub(crate) fn wait_for_callback(
    receiver: &mpsc::Receiver<Result<String, AuthError>>,
    timeout: Duration,
    cancel: Option<&ConnectCancel>,
) -> Result<String, AuthError> {
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.is_some_and(ConnectCancel::is_cancelled) {
            return Err(AuthError::timeout(
                "the interactive OAuth2 consent was cancelled",
            ));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(AuthError::timeout(
                "the interactive OAuth2 consent timed out",
            ));
        }
        match receiver.recv_timeout(remaining.min(POLL_INTERVAL)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(AuthError::protocol(
                    "the OAuth2 callback listener stopped before a callback arrived",
                ));
            }
        }
    }
}

/// Serve the first callback, then drop the listener so later connections are
/// refused. The loop polls at [`POLL_INTERVAL`] so a timeout or launch failure
/// stops the worker without a blocking `accept`.
fn serve_one(
    listener: TcpListener,
    expected_state: String,
    path: String,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Result<String, AuthError>>,
) {
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break Some(stream),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if stop.load(Ordering::SeqCst) {
                    break None;
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(_) => {
                let _ = sender.send(Err(AuthError::protocol(
                    "the OAuth2 loopback listener failed to accept a callback",
                )));
                return;
            }
        }
    };
    // Exactly one request is served; closing the listening socket here means a
    // second connection is refused rather than queued.
    drop(listener);
    let Some(stream) = stream else {
        return;
    };
    let result = handle_callback(stream, &expected_state, &path, stop.as_ref());
    let _ = sender.send(result);
}

fn handle_callback(
    mut stream: TcpStream,
    expected_state: &str,
    path: &str,
    stop: &AtomicBool,
) -> Result<String, AuthError> {
    // A Windows listener can hand an accepted socket the non-blocking mode of
    // the listener; the callback read relies on the bounded read timeout.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(CALLBACK_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CALLBACK_IO_TIMEOUT));

    let request = read_request(&mut stream, stop)?;
    let (request_path, query) = parse_request_line(&request)?;
    if request_path != path {
        let _ = write_page(&mut stream, 404, "Not Found", ERROR_PAGE);
        return Err(AuthError::protocol(
            "the OAuth2 callback path did not match the redirect URI",
        ));
    }

    let parameters = query_pairs(query);
    let received_state = first_param(&parameters, "state").unwrap_or("");
    if let Err(error) = pkce::validate_state(expected_state, received_state) {
        let _ = write_page(&mut stream, 400, "Bad Request", ERROR_PAGE);
        return Err(error);
    }
    if let Some(error_code) = first_param(&parameters, "error") {
        let _ = write_page(&mut stream, 400, "Bad Request", ERROR_PAGE);
        return Err(AuthError::authorization(format!(
            "the authorization server returned error '{error_code}'"
        )));
    }
    let Some(code) = first_param(&parameters, "code") else {
        let _ = write_page(&mut stream, 400, "Bad Request", ERROR_PAGE);
        return Err(AuthError::protocol(
            "the OAuth2 callback did not include an authorization code",
        ));
    };
    let code = code.to_owned();
    // The code is already valid; a browser that closes before the page is
    // written must not turn a successful consent into an error.
    let _ = write_page(&mut stream, 200, "OK", SUCCESS_PAGE);
    Ok(code)
}

fn read_request(stream: &mut TcpStream, stop: &AtomicBool) -> Result<String, AuthError> {
    let mut request = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if stop.load(Ordering::SeqCst) {
            return Err(AuthError::timeout(
                "the interactive OAuth2 consent timed out",
            ));
        }
        let read = stream
            .read(&mut chunk)
            .map_err(|_| AuthError::protocol("could not read the OAuth2 callback request"))?;
        if stop.load(Ordering::SeqCst) {
            return Err(AuthError::timeout(
                "the interactive OAuth2 consent timed out",
            ));
        }
        if read == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..read]);
        if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if request.len() > MAX_REQUEST_BYTES {
            return Err(AuthError::protocol(
                "the OAuth2 callback request was too large",
            ));
        }
    }
    String::from_utf8(request)
        .map_err(|_| AuthError::protocol("the OAuth2 callback request was not valid UTF-8"))
}

fn parse_request_line(request: &str) -> Result<(&str, &str), AuthError> {
    let line = request.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if !method.eq_ignore_ascii_case("GET") || !target.starts_with('/') {
        return Err(AuthError::protocol(
            "the OAuth2 callback was not a GET request",
        ));
    }
    Ok(match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    })
}

fn write_page(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
) -> Result<(), AuthError> {
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|_| AuthError::protocol("could not write the OAuth2 callback response"))?;
    stream
        .flush()
        .map_err(|_| AuthError::protocol("could not flush the OAuth2 callback response"))
}

/// Replace the `redirect_uri` query component with the URI that was bound.
fn rewrite_redirect_uri(url: &str, redirect_uri: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let encoded = crate::oauth::http::percent_encode(redirect_uri);
    let rewritten = query
        .split('&')
        .map(|pair| {
            if pair == "redirect_uri" || pair.starts_with("redirect_uri=") {
                format!("redirect_uri={encoded}")
            } else {
                pair.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("&");
    format!("{base}?{rewritten}")
}

/// A parsed loopback redirect URI.
pub(crate) struct RedirectTarget {
    pub bind_addr: IpAddr,
    /// The normalized authority host: `127.0.0.1` or `[::1]`.
    pub host: &'static str,
    /// The configured port, or `0` for an ephemeral one.
    pub port: u16,
    pub path: String,
}

/// Parse and normalize a validated `OAuth2RedirectUri`.
pub(crate) fn parse_redirect(uri: &str) -> Result<RedirectTarget, AuthError> {
    let rest = uri
        .strip_prefix("http://")
        .ok_or_else(|| AuthError::config("OAuth2RedirectUri must use http on a loopback host"))?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let path = if path.is_empty() {
        "/callback".to_owned()
    } else {
        path.to_owned()
    };
    let (host, port) = split_authority(authority)?;
    let (bind_addr, normalized_host) = if host.eq_ignore_ascii_case("[::1]") {
        (IpAddr::V6(Ipv6Addr::LOCALHOST), "[::1]")
    } else if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" {
        (IpAddr::V4(Ipv4Addr::LOCALHOST), "127.0.0.1")
    } else {
        return Err(AuthError::config(
            "OAuth2RedirectUri must name a loopback host",
        ));
    };
    Ok(RedirectTarget {
        bind_addr,
        host: normalized_host,
        port,
        path,
    })
}

fn split_authority(authority: &str) -> Result<(&str, u16), AuthError> {
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner
            .find(']')
            .ok_or_else(|| AuthError::config("OAuth2RedirectUri has an invalid IPv6 host"))?;
        let host = &authority[..end + 2];
        let rest = &inner[end + 1..];
        let port = match rest.strip_prefix(':') {
            Some(port) => Some(port),
            None if rest.is_empty() => None,
            None => {
                return Err(AuthError::config(
                    "OAuth2RedirectUri has an invalid authority",
                ));
            }
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            Some(_) => {
                return Err(AuthError::config(
                    "OAuth2RedirectUri has an invalid authority",
                ));
            }
            None => (authority, None),
        }
    };
    let port = match port {
        Some(port) => port
            .parse::<u16>()
            .map_err(|_| AuthError::config("OAuth2RedirectUri has an invalid port"))?,
        None => 0,
    };
    Ok((host, port))
}

/// The query parameters the scripted browser needs from the authorization URL.
pub(crate) struct AuthorizationParameters {
    pub state: String,
    pub code_challenge: String,
    pub redirect_uri: String,
}

pub(crate) fn authorization_parameters(url: &str) -> Result<AuthorizationParameters, AuthError> {
    let query = url
        .split_once('?')
        .map(|(_, query)| query)
        .ok_or_else(|| AuthError::protocol("the OAuth2 authorization URL had no query"))?;
    let parameters = query_pairs(query);
    let state = first_param(&parameters, "state")
        .ok_or_else(|| AuthError::protocol("the OAuth2 authorization URL had no state"))?;
    let code_challenge = first_param(&parameters, "code_challenge")
        .ok_or_else(|| AuthError::protocol("the OAuth2 authorization URL had no code challenge"))?;
    let redirect_uri = first_param(&parameters, "redirect_uri")
        .ok_or_else(|| AuthError::protocol("the OAuth2 authorization URL had no redirect URI"))?;
    Ok(AuthorizationParameters {
        state: state.to_owned(),
        code_challenge: code_challenge.to_owned(),
        redirect_uri: redirect_uri.to_owned(),
    })
}

/// The socket address a callback for `redirect_uri` connects to.
pub(crate) fn redirect_socket(redirect_uri: &str) -> Result<SocketAddr, AuthError> {
    let target = parse_redirect(redirect_uri)?;
    if target.port == 0 {
        return Err(AuthError::protocol(
            "the OAuth2 redirect URI has no bound port",
        ));
    }
    Ok(SocketAddr::new(target.bind_addr, target.port))
}

/// Split a query string into percent-decoded name/value pairs.
pub(crate) fn query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (percent_decode(name), percent_decode(value)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

pub(crate) fn first_param<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Decode `application/x-www-form-urlencoded` query components.
pub(crate) fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = hex_value(bytes[index + 1]);
                let low = hex_value(bytes[index + 2]);
                if let (Some(high), Some(low)) = (high, low) {
                    decoded.push((high << 4) | low);
                    index += 3;
                } else {
                    decoded.push(bytes[index]);
                    index += 1;
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Instant;

    use super::*;
    use crate::oauth::browser::ScriptedBrowser;
    use crate::oauth::config::{ClientAuth, Flow, OAuth2Config};
    use crate::oauth::scheme::{self, ScriptedCustomSchemeLauncher};
    use crate::odbc::{
        SQL_DRIVER_COMPLETE, SQL_DRIVER_COMPLETE_REQUIRED, SQL_DRIVER_NOPROMPT, SQL_DRIVER_PROMPT,
    };
    use crate::setup_engine::scheme as registration;

    fn config(redirect_uri: &str, timeout_ms: u64) -> OAuth2Config {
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
            custom_scheme: None,
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(30),
            interactive_timeout: Duration::from_millis(timeout_ms),
            http_policy: crate::oauth::http::HttpPolicy::default(),
            token_response_fields: crate::oauth::config::TokenResponseFields::default(),
        }
    }

    fn run_consent(
        config: &OAuth2Config,
        browser: &dyn BrowserLauncher,
    ) -> Result<ConsentGrant, AuthError> {
        let verifier = pkce::CodeVerifier::generate().expect("verifier");
        let state = pkce::generate_state().expect("state");
        let url = pkce::authorization_url(config, &verifier, &state).expect("authorization URL");
        LoopbackConsent::new(
            config.redirect_uri.clone(),
            config.interactive_timeout,
            browser,
            None,
        )
        .authorize(&url, &state, &verifier)
    }

    #[test]
    fn loopback_listener_binds_127_0_0_1_on_an_ephemeral_port_and_serves_one_request() {
        let config = config("http://127.0.0.1:0/callback", 1000);
        let browser = ScriptedBrowser::new();
        let grant = run_consent(&config, &browser).expect("consent");
        assert_eq!(grant.code, "test-code");

        let records = browser.launched();
        assert_eq!(records.len(), 1);
        let redirect_uri = &records[0].redirect_uri;
        assert!(
            redirect_uri.starts_with("http://127.0.0.1:"),
            "{redirect_uri}"
        );
        assert!(redirect_uri.ends_with("/callback"), "{redirect_uri}");
        let port: u16 = redirect_uri
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches("/callback")
            .parse()
            .expect("bound port");
        assert_ne!(port, 0);
        assert_eq!(grant.redirect_uri, *redirect_uri);

        let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        assert!(
            TcpStream::connect_timeout(&address, Duration::from_millis(250)).is_err(),
            "the listener must not serve a second connection"
        );
    }

    #[test]
    fn fixed_redirect_port_is_honored() {
        let reserved = TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let port = reserved.local_addr().expect("reserved address").port();
        drop(reserved);

        let config = config(&format!("http://127.0.0.1:{port}/callback"), 1000);
        let browser = ScriptedBrowser::new();
        let grant = run_consent(&config, &browser).expect("consent");

        let records = browser.launched();
        assert_eq!(records.len(), 1);
        assert!(
            records[0]
                .redirect_uri
                .ends_with(&format!(":{port}/callback")),
            "{}",
            records[0].redirect_uri
        );
        assert_eq!(grant.redirect_uri, records[0].redirect_uri);
    }

    #[test]
    fn callback_state_mismatch_is_28000() {
        let config = config("http://127.0.0.1:0/callback", 1000);
        let browser = ScriptedBrowser::with_state("not-the-state");
        let error = run_consent(&config, &browser).expect_err("state mismatch");
        assert_eq!(error.sql_state, "28000");
    }

    #[test]
    fn interactive_timeout_is_hy008() {
        let config = config("http://127.0.0.1:0/callback", 50);
        let browser = ScriptedBrowser::silent();
        let started = Instant::now();
        let error = run_consent(&config, &browser).expect_err("timeout");
        assert_eq!(error.sql_state, "HY008");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn interactive_timeout_interrupts_a_dribbling_callback() {
        let config = config("http://127.0.0.1:0/callback", 50);
        let browser = ScriptedBrowser::dribbling();
        let started = Instant::now();
        let error = run_consent(&config, &browser).expect_err("timeout");
        assert_eq!(error.sql_state, "HY008");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(1),
            "consent blocked for {elapsed:?}"
        );
    }

    #[test]
    fn browser_launch_failure_is_hy000() {
        let config = config("http://127.0.0.1:0/callback", 1000);
        let browser = ScriptedBrowser::failing();
        let error = run_consent(&config, &browser).expect_err("launch failure");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn consent_returns_a_minimal_html_page_and_closes() {
        let config = config("http://127.0.0.1:0/callback", 1000);
        let browser = ScriptedBrowser::new();
        run_consent(&config, &browser).expect("consent");

        let records = browser.launched();
        let record = records.first().expect("one callback");
        assert!(record.closed, "the loopback connection must close");
        let response = record.response.as_deref().expect("response");
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("Content-Type: text/html"), "{response}");
        assert!(response.contains("<html>"), "{response}");
    }

    #[test]
    fn noprompt_is_never_interactive() {
        assert!(!interactive_allowed(SQL_DRIVER_NOPROMPT));
        for mode in [
            SQL_DRIVER_PROMPT,
            SQL_DRIVER_COMPLETE,
            SQL_DRIVER_COMPLETE_REQUIRED,
        ] {
            assert!(interactive_allowed(mode), "completion mode {mode}");
        }
    }

    #[test]
    fn access_denied_is_28000() {
        let config = config("http://127.0.0.1:0/callback", 1000);
        let browser = ScriptedBrowser::with_error("access_denied");
        let error = run_consent(&config, &browser).expect_err("access denied");
        assert_eq!(error.sql_state, "28000");
    }

    /// The private-use scheme the custom-scheme tests register.
    ///
    /// The callback pipe name is a stable digest of the scheme, so a fixed
    /// scheme would make two test processes (concurrent worktrees) contend for
    /// one pipe. The process id keeps each suite's pipe private.
    fn test_scheme() -> String {
        format!("myapp-{}", std::process::id())
    }

    /// A throwaway HKCU-relative root with the test scheme registered.
    struct SchemeRoot(String);

    impl SchemeRoot {
        fn new(unique: &str) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = format!(
                r"Software\flex-odbc-tests\interactive-{}-{unique}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            // SAFETY: the crate's tests run with `--test-threads=1`.
            unsafe { std::env::set_var(registration::SCHEME_ROOT_ENV, &root) };
            registration::register(&test_scheme()).expect("register the test scheme");
            Self(root)
        }
    }

    impl Drop for SchemeRoot {
        fn drop(&mut self) {
            let _ = crate::platform::registry::delete(
                crate::platform::registry::Root::CurrentUser,
                &self.0,
            );
            // SAFETY: as in `SchemeRoot::new`.
            unsafe { std::env::remove_var(registration::SCHEME_ROOT_ENV) };
        }
    }

    /// Accept direct pipe clients in unit tests; the conformance tier drives
    /// the real helper image instead.
    struct Bypass;

    impl Bypass {
        fn new() -> Self {
            scheme::allow_unverified_clients(true);
            Self
        }
    }

    impl Drop for Bypass {
        fn drop(&mut self) {
            scheme::allow_unverified_clients(false);
        }
    }

    fn custom_config(timeout_ms: u64) -> OAuth2Config {
        let custom_scheme = test_scheme();
        let mut config = config(&format!("{custom_scheme}:/callback"), timeout_ms);
        config.custom_scheme = Some(custom_scheme);
        config
    }

    fn run_custom_consent(
        config: &OAuth2Config,
        browser: &dyn BrowserLauncher,
    ) -> Result<ConsentGrant, AuthError> {
        let verifier = pkce::CodeVerifier::generate().expect("verifier");
        let state = pkce::generate_state().expect("state");
        let url = pkce::authorization_url(config, &verifier, &state).expect("authorization URL");
        CustomSchemeConsent::new(
            config.custom_scheme.clone().expect("custom scheme"),
            config.redirect_uri.clone(),
            config.interactive_timeout,
            browser,
            None,
        )
        .authorize(&url, &state, &verifier)
    }

    #[test]
    fn custom_scheme_callback_serves_one_pipe_request_and_validates_state() {
        let _root = SchemeRoot::new("serve");
        let _bypass = Bypass::new();
        let config = custom_config(1000);
        let browser = ScriptedCustomSchemeLauncher::new();
        let custom_scheme = test_scheme();
        let redirect_uri = format!("{custom_scheme}:/callback");

        let grant = run_custom_consent(&config, &browser).expect("consent");
        assert_eq!(grant.code, "test-code");
        assert_eq!(grant.redirect_uri, redirect_uri);

        let records = browser.launched();
        assert_eq!(records.len(), 1);
        assert!(records[0].forwarded);
        assert_eq!(records[0].redirect_uri, redirect_uri);

        // The pipe was closed and deleted: a new one can be created.
        let pipe = scheme::CallbackPipe::create(&custom_scheme, &redirect_uri, "state")
            .expect("the pipe was deleted after the reply");
        drop(pipe);
    }

    #[test]
    fn custom_scheme_callback_state_mismatch_is_28000() {
        let _root = SchemeRoot::new("state");
        let _bypass = Bypass::new();
        let config = custom_config(1000);
        let browser = ScriptedCustomSchemeLauncher::new().with_state("not-the-state");
        let error = run_custom_consent(&config, &browser).expect_err("state mismatch");
        assert_eq!(error.sql_state, "28000");
    }

    enum RawKind {
        NoCode,
        Empty,
        Oversized,
    }

    struct RawLauncher(RawKind);

    impl BrowserLauncher for RawLauncher {
        fn launch(&self, url: &str) -> Result<(), AuthError> {
            let parameters = authorization_parameters(url)?;
            let message = match self.0 {
                RawKind::NoCode => format!(
                    "{}?state={}",
                    parameters.redirect_uri,
                    crate::oauth::http::percent_encode(&parameters.state)
                ),
                RawKind::Empty => String::new(),
                RawKind::Oversized => format!(
                    "{}?code={}&state={}",
                    parameters.redirect_uri,
                    "a".repeat(20_000),
                    crate::oauth::http::percent_encode(&parameters.state)
                ),
            };
            let _ = scheme::forward_raw_for_test(&parameters.redirect_uri, &message);
            Ok(())
        }
    }

    #[test]
    fn custom_scheme_callback_malformed_request_is_hy000() {
        let _root = SchemeRoot::new("malformed");
        let _bypass = Bypass::new();
        for kind in [RawKind::NoCode, RawKind::Empty, RawKind::Oversized] {
            let config = custom_config(1000);
            let error =
                run_custom_consent(&config, &RawLauncher(kind)).expect_err("malformed callback");
            assert_eq!(error.sql_state, "HY000", "{}", error.message);
        }
    }

    #[test]
    fn custom_scheme_callback_access_denied_is_28000() {
        let _root = SchemeRoot::new("denied");
        let _bypass = Bypass::new();
        let config = custom_config(1000);
        let browser = ScriptedCustomSchemeLauncher::new().with_error("access_denied");
        let error = run_custom_consent(&config, &browser).expect_err("access denied");
        assert_eq!(error.sql_state, "28000");
    }

    #[test]
    fn custom_scheme_callback_timeout_is_hy008() {
        let _root = SchemeRoot::new("timeout");
        let config = custom_config(50);
        let browser = ScriptedCustomSchemeLauncher::silent();
        let started = Instant::now();
        let error = run_custom_consent(&config, &browser).expect_err("timeout");
        assert_eq!(error.sql_state, "HY008");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn custom_scheme_foreign_callback_is_ignored_and_times_out() {
        let _root = SchemeRoot::new("foreign-client");
        // No image-check bypass: the callback comes from this test process,
        // which is not the registered helper, so the host refuses it and keeps
        // waiting until the consent bound expires.
        let config = custom_config(200);
        let browser = ScriptedCustomSchemeLauncher::new();
        let started = Instant::now();
        let error = run_custom_consent(&config, &browser).expect_err("stolen callback");
        assert_eq!(error.sql_state, "HY008", "{}", error.message);
        assert!(
            browser.launched()[0].forwarded,
            "the client reached the pipe"
        );
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn custom_scheme_second_callback_is_refused() {
        let _root = SchemeRoot::new("second");
        let _bypass = Bypass::new();
        let config = custom_config(1000);
        let browser = ScriptedCustomSchemeLauncher::new().second_callback();
        run_custom_consent(&config, &browser).expect("the first callback completes the consent");
        let records = browser.launched();
        assert_eq!(records.len(), 1);
        assert!(records[0].forwarded);
        assert!(
            records[0].second_refused,
            "the second callback must be refused"
        );
    }

    #[test]
    fn custom_scheme_callback_channel_busy_is_hy000() {
        let _root = SchemeRoot::new("busy");
        let config = custom_config(300);
        let (sender, receiver) = mpsc::channel();
        let first_config = config.clone();
        let first = std::thread::spawn(move || {
            struct Signal(mpsc::Sender<()>);
            impl BrowserLauncher for Signal {
                fn launch(&self, _: &str) -> Result<(), AuthError> {
                    let _ = self.0.send(());
                    Ok(())
                }
            }
            run_custom_consent(&first_config, &Signal(sender))
        });

        receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("the first pipe was created");
        let error = run_custom_consent(&config, &ScriptedCustomSchemeLauncher::new())
            .expect_err("the channel is busy");
        assert_eq!(error.sql_state, "HY000");

        let first = first.join().expect("the first consent thread");
        assert_eq!(first.expect_err("timeout").sql_state, "HY008");
    }
}
