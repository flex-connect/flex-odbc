//! The system-browser launch seam (ADR 0009 decision 7).
//!
//! Production opens the URL through `ShellExecuteW`. Tests install a
//! process-global [`ScriptedBrowser`] that records the URL and drives exactly
//! one loopback callback, so no real browser is ever opened.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::oauth::http::percent_encode;
use crate::oauth::interactive::{
    AuthorizationParameters, authorization_parameters, parse_redirect, redirect_socket,
};
use crate::odbc::auth::AuthError;

/// Open `url` in the system browser.
pub(crate) trait BrowserLauncher: Send + Sync {
    fn launch(&self, url: &str) -> Result<(), AuthError>;
}

/// The production launcher: the Windows shell's default browser.
pub(crate) struct SystemBrowser;

impl BrowserLauncher for SystemBrowser {
    fn launch(&self, url: &str) -> Result<(), AuthError> {
        crate::platform::open_browser(url).map_err(|error| AuthError::protocol(error.to_string()))
    }
}

/// One URL a [`ScriptedBrowser`] opened and the callback it drove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRecord {
    pub url: String,
    pub state: String,
    pub code_challenge: String,
    pub redirect_uri: String,
    /// The raw HTTP response, when a callback was driven.
    pub response: Option<String>,
    /// Whether the loopback connection closed without a read timeout.
    pub closed: bool,
}

#[derive(Debug, Clone)]
enum BrowserCallback {
    Success,
    State(String),
    Error(String),
    Silent,
    Dribble,
}

/// A headless browser launcher for tests and the conformance harness.
///
/// `launch` parses the authorization URL, records it, and drives one callback
/// to the recorded `redirect_uri`. `failing` returns a launch error instead,
/// `silent` records the URL without calling back, and `dribbling` opens the
/// connection but never finishes the request headers.
pub struct ScriptedBrowser {
    fail: bool,
    callback: BrowserCallback,
    records: Mutex<Vec<LaunchRecord>>,
}

impl Default for ScriptedBrowser {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedBrowser {
    /// A launcher that drives a successful callback with `code=test-code`.
    pub fn new() -> Self {
        Self {
            fail: false,
            callback: BrowserCallback::Success,
            records: Mutex::new(Vec::new()),
        }
    }

    /// A launcher whose `launch` always fails (`HY000`).
    pub fn failing() -> Self {
        Self {
            fail: true,
            ..Self::new()
        }
    }

    /// A launcher that records the URL but never calls back.
    pub fn silent() -> Self {
        Self {
            callback: BrowserCallback::Silent,
            ..Self::new()
        }
    }

    /// A launcher that connects and dribbles one byte at a time without ever
    /// completing the request headers, so a consent timeout interrupts a
    /// blocked read.
    pub fn dribbling() -> Self {
        Self {
            callback: BrowserCallback::Dribble,
            ..Self::new()
        }
    }

    /// A launcher that sends `state` instead of the URL's state.
    pub fn with_state(state: impl Into<String>) -> Self {
        Self {
            callback: BrowserCallback::State(state.into()),
            ..Self::new()
        }
    }

    /// A launcher that sends `error=<code>` with the URL's state.
    pub fn with_error(error: impl Into<String>) -> Self {
        Self {
            callback: BrowserCallback::Error(error.into()),
            ..Self::new()
        }
    }

    /// Every launch this launcher observed, in order.
    pub fn launched(&self) -> Vec<LaunchRecord> {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn record(&self, record: LaunchRecord) {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(record);
    }
}

impl BrowserLauncher for ScriptedBrowser {
    fn launch(&self, url: &str) -> Result<(), AuthError> {
        if self.fail {
            return Err(AuthError::protocol(
                "the scripted browser launcher was configured to fail",
            ));
        }
        let Ok(parameters) = authorization_parameters(url) else {
            // The device flow opens a `verification_uri_complete`, which is not
            // an authorization-code URL. Record the launch without a callback.
            self.record(LaunchRecord {
                url: url.to_owned(),
                state: String::new(),
                code_challenge: String::new(),
                redirect_uri: String::new(),
                response: None,
                closed: false,
            });
            return Ok(());
        };
        let mut record = LaunchRecord {
            url: url.to_owned(),
            state: parameters.state.clone(),
            code_challenge: parameters.code_challenge.clone(),
            redirect_uri: parameters.redirect_uri.clone(),
            response: None,
            closed: false,
        };
        let result = match &self.callback {
            BrowserCallback::Silent => {
                self.record(record);
                return Ok(());
            }
            BrowserCallback::Dribble => {
                drive_dribble(&parameters);
                self.record(record);
                return Ok(());
            }
            BrowserCallback::Success => drive_callback(&parameters, None, None),
            BrowserCallback::State(state) => drive_callback(&parameters, Some(state), None),
            BrowserCallback::Error(error) => drive_callback(&parameters, None, Some(error)),
        }
        .map(|outcome| {
            record.response = Some(outcome.response);
            record.closed = outcome.closed;
        });
        self.record(record);
        result
    }
}

impl BrowserLauncher for Arc<ScriptedBrowser> {
    fn launch(&self, url: &str) -> Result<(), AuthError> {
        (**self).launch(url)
    }
}

struct CallbackOutcome {
    response: String,
    closed: bool,
}

const TEST_CODE: &str = "test-code";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
const CALLBACK_IO_TIMEOUT: Duration = Duration::from_millis(500);
const DRIBBLE_INTERVAL: Duration = Duration::from_millis(100);
const DRIBBLE_BYTES: usize = 50;

/// Connect and dribble one byte at a time without ever completing the request
/// headers. The loop is bounded and exits as soon as the listener closes.
fn drive_dribble(parameters: &AuthorizationParameters) {
    let Ok(address) = redirect_socket(&parameters.redirect_uri) else {
        return;
    };
    thread::spawn(move || {
        let Ok(mut stream) = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) else {
            return;
        };
        drop(stream.set_write_timeout(Some(CALLBACK_IO_TIMEOUT)));
        for _ in 0..DRIBBLE_BYTES {
            if stream.write_all(b"X").is_err() {
                return;
            }
            drop(stream.flush());
            thread::sleep(DRIBBLE_INTERVAL);
        }
    });
}

fn drive_callback(
    parameters: &AuthorizationParameters,
    state: Option<&str>,
    error: Option<&str>,
) -> Result<CallbackOutcome, AuthError> {
    let address = redirect_socket(&parameters.redirect_uri)?;
    let target = parse_redirect(&parameters.redirect_uri)?;
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|_| {
        AuthError::protocol("the scripted browser could not reach the OAuth2 loopback listener")
    })?;
    drop(stream.set_read_timeout(Some(CALLBACK_IO_TIMEOUT)));
    drop(stream.set_write_timeout(Some(CALLBACK_IO_TIMEOUT)));

    let state = state.unwrap_or(&parameters.state);
    let query = match error {
        Some(error) => format!(
            "error={}&state={}",
            percent_encode(error),
            percent_encode(state)
        ),
        None => format!(
            "code={}&state={}",
            percent_encode(TEST_CODE),
            percent_encode(state)
        ),
    };
    let request = format!(
        "GET {}?{query} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n\r\n",
        target.path, target.host, target.port
    );
    stream.write_all(request.as_bytes()).map_err(|_| {
        AuthError::protocol("the scripted browser could not send the OAuth2 callback")
    })?;
    stream.flush().map_err(|_| {
        AuthError::protocol("the scripted browser could not send the OAuth2 callback")
    })?;

    let mut response = Vec::new();
    let closed = stream.read_to_end(&mut response).is_ok();
    Ok(CallbackOutcome {
        response: String::from_utf8_lossy(&response).into_owned(),
        closed,
    })
}

/// Test seam: the headless launcher the consent path uses instead of the
/// system browser. Production never installs one.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_BROWSER: Mutex<Option<Arc<ScriptedBrowser>>> = Mutex::new(None);

/// Install a scripted browser for the next consent and return a handle the
/// caller keeps to inspect what it recorded.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_browser(browser: ScriptedBrowser) -> Arc<ScriptedBrowser> {
    let browser = Arc::new(browser);
    *SCRIPTED_BROWSER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&browser));
    browser
}

/// Remove and return the installed scripted browser, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_browser() -> Option<Arc<ScriptedBrowser>> {
    SCRIPTED_BROWSER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// The installed scripted browser, captured into an environment's seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_browser() -> Option<Arc<ScriptedBrowser>> {
    SCRIPTED_BROWSER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The launcher the consent path uses: the captured scripted browser,
/// otherwise the system browser.
pub(crate) fn launcher_with(scripted: Option<Arc<ScriptedBrowser>>) -> Box<dyn BrowserLauncher> {
    match scripted {
        Some(browser) => Box::new(browser),
        None => Box::new(SystemBrowser),
    }
}
