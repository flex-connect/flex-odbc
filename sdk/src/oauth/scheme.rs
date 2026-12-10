//! The one-shot named-pipe callback for a private-use custom-scheme redirect
//! (ADR 0009 decision 12).
//!
//! The host creates `\\.\pipe\flex-odbc-oauth-<id>`, where `<id>` is a stable
//! SHA-256 digest of the normalized scheme. The staged helper forwards the
//! browser's invocation to that pipe and keeps the URI in memory only. The
//! host verifies the pipe client is the registered helper image, accepts
//! exactly one bounded message, validates the path and `state`, replies, then
//! closes and deletes the pipe. A second concurrent connect on the same scheme
//! cannot create the single-instance pipe and is `HY000`.
//!
//! This module is the portable orchestration and the scripted-launcher seam;
//! the Win32 pipe transport lives in [`crate::platform::oauth_pipe`].

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::oauth::{ConnectCancel, interactive, pkce};
use crate::odbc::auth::AuthError;

/// The pipe-name prefix.
pub const PIPE_PREFIX: &str = r"\\.\pipe\flex-odbc-oauth-";
/// The synthetic code the scripted launcher forwards.
const TEST_CODE: &str = "test-code";

/// The deterministic pipe name for a normalized scheme.
pub fn pipe_name(scheme: &str) -> String {
    let digest = Sha256::digest(scheme.to_ascii_lowercase().as_bytes());
    let mut id = String::with_capacity(digest.len() * 2);
    for byte in digest {
        id.push_str(&format!("{byte:02x}"));
    }
    format!("{PIPE_PREFIX}{id}")
}

/// The pipe name a custom-scheme redirect URI uses, or `None` for a loopback
/// or invalid URI.
pub fn custom_scheme_pipe_name(redirect_uri: &str) -> Option<String> {
    crate::oauth::config::custom_scheme_of(redirect_uri).map(|scheme| pipe_name(&scheme))
}

/// The registration precheck run before the browser is launched. A missing,
/// foreign, or unreadable per-user registration is `IM001`.
pub(crate) fn check_registration(scheme: &str) -> Result<(), AuthError> {
    crate::setup_engine::scheme::check_registered(scheme)
        .map(|_| ())
        .map_err(|error| {
            AuthError::config(format!(
                "OAuth2RedirectUri scheme '{scheme}' is not registered for the current user by this driver: {error}"
            ))
        })
}

/// Test seam: accept a direct pipe client that is not the helper image. The
/// SDK-conformance tier drives the real helper binary and never enables this.
#[cfg(all(test, windows))]
pub(crate) fn allow_unverified_clients(allow: bool) {
    crate::platform::oauth_pipe::allow_unverified_clients(allow);
}

/// The expected redirect URI and state of one callback.
struct Expectation {
    redirect_uri: String,
    state: String,
}

/// A created callback pipe and its serving thread.
pub(crate) struct CallbackPipe {
    #[cfg(windows)]
    server: crate::platform::oauth_pipe::Server,
}

impl CallbackPipe {
    /// Create the single-instance pipe and start its serving thread. A pipe
    /// that already exists (a concurrent connect on the same scheme) is
    /// `HY000`.
    pub(crate) fn create(scheme: &str, redirect_uri: &str, state: &str) -> Result<Self, AuthError> {
        #[cfg(windows)]
        {
            let expected = Expectation {
                redirect_uri: redirect_uri.to_owned(),
                state: state.to_owned(),
            };
            let image = crate::setup_engine::scheme::helper_path();
            let server = crate::platform::oauth_pipe::Server::create(
                &pipe_name(scheme),
                image.as_deref(),
                move |message| parse_callback(&expected, message),
            )?;
            Ok(Self { server })
        }
        #[cfg(not(windows))]
        {
            let _ = (scheme, redirect_uri, state);
            Err(AuthError::protocol(
                "the OAuth2 custom-scheme callback pipe is only available on Windows",
            ))
        }
    }

    /// Wait for the one callback, the consent timeout, or a cancel, then stop
    /// and join the serving thread.
    pub(crate) fn wait(
        &mut self,
        timeout: Duration,
        cancel: Option<&ConnectCancel>,
    ) -> Result<String, AuthError> {
        #[cfg(windows)]
        {
            let result = interactive::wait_for_callback(self.server.receiver(), timeout, cancel);
            self.server.shutdown();
            result
        }
        #[cfg(not(windows))]
        {
            let _ = (timeout, cancel);
            Err(AuthError::protocol(
                "the OAuth2 custom-scheme callback pipe is only available on Windows",
            ))
        }
    }
}

/// A record of one scripted custom-scheme launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSchemeLaunchRecord {
    pub url: String,
    pub state: String,
    pub redirect_uri: String,
    /// Whether a callback reached the pipe.
    pub forwarded: bool,
    /// Whether a second callback after the first was refused.
    pub second_refused: bool,
    /// The helper's stdout, for the no-output assertion.
    pub stdout: String,
    /// The helper's stderr, for the no-output assertion.
    pub stderr: String,
}

#[derive(Debug, Clone)]
enum Forwarder {
    /// Forward from this test process (unit tests, with the image check
    /// bypassed; also the "stolen callback" case when it is not).
    Direct,
    /// Spawn the staged helper binary.
    Helper(PathBuf),
}

#[derive(Debug, Clone)]
enum Callback {
    Success,
    State(String),
    Error(String),
    Silent,
    Second,
}

/// A headless custom-scheme launcher for tests and the conformance harness.
///
/// It parses the authorization URL, records it, and forwards a synthetic
/// callback URI over the named pipe. `silent` records without forwarding,
/// `with_state` sends a wrong state, `with_error` sends an OAuth error, and
/// `second_callback` attempts a second callback after the first. `helper`
/// spawns the real staged helper so the image check and no-output rule are
/// exercised end to end.
pub struct ScriptedCustomSchemeLauncher {
    forwarder: Forwarder,
    callback: Callback,
    records: Mutex<Vec<CustomSchemeLaunchRecord>>,
}

impl Default for ScriptedCustomSchemeLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedCustomSchemeLauncher {
    /// A launcher that forwards one successful callback from this process.
    pub fn new() -> Self {
        Self {
            forwarder: Forwarder::Direct,
            callback: Callback::Success,
            records: Mutex::new(Vec::new()),
        }
    }

    /// A launcher that spawns the staged helper binary.
    pub fn helper() -> Self {
        let path = crate::setup_engine::scheme::helper_path()
            .unwrap_or_else(|| PathBuf::from(crate::setup_engine::scheme::HELPER_EXE));
        Self {
            forwarder: Forwarder::Helper(path),
            ..Self::new()
        }
    }

    /// A launcher that records the URL but never forwards a callback.
    pub fn silent() -> Self {
        Self {
            callback: Callback::Silent,
            ..Self::new()
        }
    }

    /// A launcher that sends `state` instead of the URL's state.
    pub fn with_state(mut self, state: impl Into<String>) -> Self {
        self.callback = Callback::State(state.into());
        self
    }

    /// A launcher that sends `error=<code>` with the URL's state.
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.callback = Callback::Error(error.into());
        self
    }

    /// A launcher that forwards a successful callback, then attempts a second.
    pub fn second_callback(mut self) -> Self {
        self.callback = Callback::Second;
        self
    }

    /// Every launch this launcher observed, in order.
    pub fn launched(&self) -> Vec<CustomSchemeLaunchRecord> {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn record(&self, record: CustomSchemeLaunchRecord) {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(record);
    }
}

impl crate::oauth::browser::BrowserLauncher for ScriptedCustomSchemeLauncher {
    fn launch(&self, url: &str) -> Result<(), AuthError> {
        let Ok(parameters) = interactive::authorization_parameters(url) else {
            return Ok(());
        };
        let Some(scheme) = crate::oauth::config::custom_scheme_of(&parameters.redirect_uri) else {
            return Ok(());
        };
        let mut record = CustomSchemeLaunchRecord {
            url: url.to_owned(),
            state: parameters.state.clone(),
            redirect_uri: parameters.redirect_uri.clone(),
            forwarded: false,
            second_refused: false,
            stdout: String::new(),
            stderr: String::new(),
        };
        if matches!(self.callback, Callback::Silent) {
            self.record(record);
            return Ok(());
        }

        let (callback_state, error) = match &self.callback {
            Callback::State(state) => (state.as_str(), None),
            Callback::Error(error) => (parameters.state.as_str(), Some(error.as_str())),
            _ => (parameters.state.as_str(), None),
        };
        let uri = match error {
            Some(error) => format!(
                "{}?error={}&state={}",
                parameters.redirect_uri,
                crate::oauth::http::percent_encode(error),
                crate::oauth::http::percent_encode(callback_state)
            ),
            None => format!(
                "{}?code={}&state={}",
                parameters.redirect_uri,
                crate::oauth::http::percent_encode(TEST_CODE),
                crate::oauth::http::percent_encode(callback_state)
            ),
        };

        record.forwarded = match &self.forwarder {
            Forwarder::Direct => forward_direct(&scheme, &uri),
            Forwarder::Helper(path) => match std::process::Command::new(path)
                .args(["--scheme", &scheme, &uri])
                .output()
            {
                Ok(output) => {
                    record.stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                    record.stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                    output.status.success()
                }
                Err(_) => false,
            },
        };

        if matches!(self.callback, Callback::Second) {
            // The host closes and deletes the pipe after replying to the first
            // callback; a short pause makes the second attempt deterministic.
            thread::sleep(Duration::from_millis(100));
            record.second_refused = !forward_direct(&scheme, &uri);
        }
        self.record(record);
        Ok(())
    }
}

impl crate::oauth::browser::BrowserLauncher for Arc<ScriptedCustomSchemeLauncher> {
    fn launch(&self, url: &str) -> Result<(), AuthError> {
        (**self).launch(url)
    }
}

#[cfg(windows)]
fn forward_direct(scheme: &str, uri: &str) -> bool {
    crate::platform::oauth_pipe::forward(&pipe_name(scheme), uri)
}

#[cfg(not(windows))]
fn forward_direct(_scheme: &str, _uri: &str) -> bool {
    false
}

/// Test seam: write a raw message to the callback pipe, for malformed-message
/// cases the scripted launcher does not model.
#[cfg(all(test, windows))]
pub(crate) fn forward_raw_for_test(redirect_uri: &str, message: &str) -> bool {
    let Some(scheme) = crate::oauth::config::custom_scheme_of(redirect_uri) else {
        return false;
    };
    crate::platform::oauth_pipe::forward(&pipe_name(&scheme), message)
}

static SCRIPTED_CUSTOM_SCHEME: Mutex<Option<Arc<ScriptedCustomSchemeLauncher>>> = Mutex::new(None);

/// Install a scripted custom-scheme launcher and return a handle the caller
/// keeps to inspect what it recorded.
pub fn install_scripted_custom_scheme_launcher(
    launcher: ScriptedCustomSchemeLauncher,
) -> Arc<ScriptedCustomSchemeLauncher> {
    let launcher = Arc::new(launcher);
    *SCRIPTED_CUSTOM_SCHEME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&launcher));
    launcher
}

/// Remove and return the installed scripted custom-scheme launcher, if any.
pub fn take_scripted_custom_scheme_launcher() -> Option<Arc<ScriptedCustomSchemeLauncher>> {
    SCRIPTED_CUSTOM_SCHEME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

pub(crate) fn installed_custom_scheme_launcher() -> Option<Arc<ScriptedCustomSchemeLauncher>> {
    SCRIPTED_CUSTOM_SCHEME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Validate one callback message against the expected redirect URI and state.
fn parse_callback(expected: &Expectation, message: &str) -> Result<String, AuthError> {
    let message = message.trim_end_matches('\r');
    let (base, query) = match message.split_once('?') {
        Some((base, query)) => (base, query),
        None => (message, ""),
    };
    if !callback_base_matches(base, &expected.redirect_uri) {
        return Err(AuthError::protocol(
            "the OAuth2 custom-scheme callback path did not match the redirect URI",
        ));
    }
    let parameters = interactive::query_pairs(query);
    let received_state = interactive::first_param(&parameters, "state").unwrap_or("");
    pkce::validate_state(&expected.state, received_state)?;
    if let Some(error_code) = interactive::first_param(&parameters, "error") {
        return Err(AuthError::authorization(format!(
            "the authorization server returned error '{error_code}'"
        )));
    }
    match interactive::first_param(&parameters, "code") {
        Some(code) if !code.is_empty() => Ok(code.to_owned()),
        _ => Err(AuthError::protocol(
            "the OAuth2 custom-scheme callback did not include an authorization code",
        )),
    }
}

fn callback_base_matches(base: &str, redirect_uri: &str) -> bool {
    let Some((base_scheme, base_rest)) = base.split_once(':') else {
        return false;
    };
    let Some((redirect_scheme, redirect_rest)) = redirect_uri.split_once(':') else {
        return false;
    };
    base_scheme.eq_ignore_ascii_case(redirect_scheme) && base_rest == redirect_rest
}
