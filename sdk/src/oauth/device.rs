//! The OAuth2 device authorization grant (RFC 8628; ADR 0009 decisions 5-10).
//!
//! The host requests a device code, presents `user_code` and the verification
//! URI through a [`DeviceCodePresenter`], polls the token endpoint at the
//! server's interval, and honors both the device code's `expires_in` and the
//! interactive consent bound. Every device-flow value is a [`Secret`], so a
//! derived `Debug` cannot print one. The clock, presenter, and browser are
//! seams: production sleeps, shows a message box, and opens the complete URI;
//! tests install scripted replacements.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value};
use zeroize::Zeroize;

use crate::auth_error::AuthError;
use crate::oauth::ConnectCancel;
use crate::oauth::browser::BrowserLauncher;
use crate::oauth::config::{OAuth2Config, TokenResponseFields};
use crate::oauth::http::{
    DEVICE_GRANT_TYPE, ExchangeCancel, FormRequest, HttpResponse, HttpTransport, reject_redirect,
};
use crate::oauth::token::{self, AccessToken, ZeroizingValue, take_string_from_object};
use crate::secret::Secret;
use crate::sync::MutexExt;

/// The default poll interval when the device authorization response omits
/// `interval` (RFC 8628 §3.2).
const DEFAULT_INTERVAL: Duration = Duration::from_secs(5);
/// The `slow_down` increment (RFC 8628 §3.5).
const SLOW_DOWN_INCREMENT: Duration = Duration::from_secs(5);

/// The prompt a [`DeviceCodePresenter`] shows. Every device-flow value is a
/// [`Secret`]; `expires_in` is the code's lifetime.
#[derive(Clone, Debug)]
pub struct DeviceCodePrompt {
    pub user_code: Secret<String>,
    pub verification_uri: Secret<String>,
    pub verification_uri_complete: Option<Secret<String>>,
    pub expires_in: Duration,
}

/// The interactive device-code presentation seam (ADR 0009 decision 7).
pub(crate) trait DeviceCodePresenter: Send + Sync {
    /// Show the prompt. Returns promptly; the presentation may outlive the
    /// call. A presenter that cannot display the prompt fails the connect.
    fn present(&self, prompt: &DeviceCodePrompt) -> Result<(), AuthError>;
    /// Best-effort dismissal after polling ends.
    fn dismiss(&self);
}

/// The monotonic clock seam. Production sleeps; tests advance `now` and record
/// the requested interval.
pub(crate) trait DeviceCodeClock: Send + Sync {
    /// Monotonic time since the flow started.
    fn now(&self) -> Duration;
    /// Wait for `interval`.
    fn sleep(&self, interval: Duration);
    /// Wait for `interval`, waking early when `cancel` is signalled. Returns
    /// `true` when the wait was cancelled.
    fn sleep_cancellable(&self, interval: Duration, cancel: &ConnectCancel) -> bool {
        self.sleep(interval);
        cancel.is_cancelled()
    }
}

/// The production clock: elapsed time from construction and a real sleep.
pub(crate) struct SystemDeviceCodeClock {
    origin: std::time::Instant,
}

impl SystemDeviceCodeClock {
    pub(crate) fn start() -> Self {
        Self {
            origin: std::time::Instant::now(),
        }
    }
}

impl DeviceCodeClock for SystemDeviceCodeClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    fn sleep(&self, interval: Duration) {
        std::thread::sleep(interval);
    }

    fn sleep_cancellable(&self, interval: Duration, cancel: &ConnectCancel) -> bool {
        cancel.wait_timeout(interval)
    }
}

/// The production presenter: the platform message box on a dedicated thread.
#[cfg(windows)]
pub(crate) struct SystemDeviceCodePresenter {
    inner: crate::platform::device_prompt::Presenter,
}

#[cfg(windows)]
impl SystemDeviceCodePresenter {
    pub(crate) fn new() -> Self {
        Self {
            inner: crate::platform::device_prompt::Presenter::new(),
        }
    }
}

#[cfg(windows)]
impl DeviceCodePresenter for SystemDeviceCodePresenter {
    fn present(&self, prompt: &DeviceCodePrompt) -> Result<(), AuthError> {
        let text = format!(
            "To sign in, open\n{}\nand enter the code\n{}",
            prompt.verification_uri.expose(),
            prompt.user_code.expose()
        );
        self.inner
            .present(&text, "flex-odbc sign-in")
            .map_err(|error| {
                AuthError::protocol(format!("the device-code prompt could not start: {error}"))
            })
    }

    fn dismiss(&self) {
        self.inner.dismiss();
    }
}

/// The host is Windows-only; the message box is unavailable elsewhere.
#[cfg(not(windows))]
pub(crate) struct SystemDeviceCodePresenter;

#[cfg(not(windows))]
impl SystemDeviceCodePresenter {
    pub(crate) fn new() -> Self {
        Self
    }
}

#[cfg(not(windows))]
impl DeviceCodePresenter for SystemDeviceCodePresenter {
    fn present(&self, _prompt: &DeviceCodePrompt) -> Result<(), AuthError> {
        Err(AuthError::protocol(
            "the device-code prompt requires Windows",
        ))
    }

    fn dismiss(&self) {}
}

/// A parsed device authorization response (RFC 8628 §3.2).
#[derive(Debug)]
pub(crate) struct DeviceAuthorization {
    pub device_code: Secret<String>,
    pub user_code: Secret<String>,
    pub verification_uri: Secret<String>,
    pub verification_uri_complete: Option<Secret<String>>,
    pub expires_in: Duration,
    pub interval: Duration,
}

/// The test and production seams one device flow uses.
pub(crate) struct DeviceRunner<'a> {
    pub presenter: &'a dyn DeviceCodePresenter,
    /// `None` asks production to start its clock from the device authorization
    /// response time, which is where RFC 8628 measures both bounds.
    pub clock: Option<&'a dyn DeviceCodeClock>,
    pub browser: &'a dyn BrowserLauncher,
    /// The DBC's connect-in-progress signal, so a cancel wakes the poll.
    pub cancel: Option<&'a ConnectCancel>,
}

/// Request a device code and parse the response.
pub(crate) fn request_authorization(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    device_endpoint: &str,
) -> Result<DeviceAuthorization, AuthError> {
    let client_id = config
        .client_id
        .as_deref()
        .filter(|client_id| !client_id.is_empty())
        .ok_or_else(|| AuthError::config("the device_code flow requires OAuth2ClientId"))?;
    let mut fields = vec![("client_id".to_owned(), client_id.to_owned())];
    if let Some(scope) = config.scope.as_deref().filter(|scope| !scope.is_empty()) {
        fields.push(("scope".to_owned(), scope.to_owned()));
    }
    let mut request = FormRequest {
        url: device_endpoint.to_owned(),
        fields,
        basic_authorization: None,
    };
    let response = transport
        .post_form(&mut request, config.http_timeout)
        .map_err(|error| {
            AuthError::connection(format!(
                "the OAuth2 device authorization request failed: {}",
                error.message
            ))
        })?;
    parse_authorization_response(&response)
}

/// Present the code and poll until the token endpoint answers.
pub(crate) fn poll(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    token_endpoint: &str,
    authorization: &DeviceAuthorization,
    runner: &DeviceRunner<'_>,
) -> Result<AccessToken, AuthError> {
    let prompt = DeviceCodePrompt {
        user_code: authorization.user_code.clone(),
        verification_uri: authorization.verification_uri.clone(),
        verification_uri_complete: authorization.verification_uri_complete.clone(),
        expires_in: authorization.expires_in,
    };
    runner.presenter.present(&prompt)?;
    if let Some(complete) = &prompt.verification_uri_complete
        && valid_verification_uri(prompt.verification_uri.expose())
        && valid_verification_uri(complete.expose())
    {
        // The message box already shows the base URI and code, so a failed
        // launch is not fatal (ADR 0009 decision 7).
        drop(runner.browser.launch(complete.expose()));
    }

    // Production starts its clock here, after the device authorization
    // response; the scripted clock is installed before the flow and its origin
    // is the flow's start either way.
    let system_clock;
    let clock: &dyn DeviceCodeClock = match runner.clock {
        Some(clock) => clock,
        None => {
            system_clock = SystemDeviceCodeClock::start();
            &system_clock
        }
    };

    let result = poll_until_token(
        config,
        transport,
        token_endpoint,
        authorization,
        clock,
        runner.cancel,
    );
    runner.presenter.dismiss();
    result
}

fn poll_until_token(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    token_endpoint: &str,
    authorization: &DeviceAuthorization,
    clock: &dyn DeviceCodeClock,
    cancel: Option<&ConnectCancel>,
) -> Result<AccessToken, AuthError> {
    let client_id = config
        .client_id
        .as_deref()
        .filter(|client_id| !client_id.is_empty())
        .ok_or_else(|| AuthError::config("the device_code flow requires OAuth2ClientId"))?;

    // The earlier bound wins: the device code's lifetime is `28000`, the
    // consent bound is `HY008`.
    let (bound, expired) = if authorization.expires_in <= config.interactive_timeout {
        (
            authorization.expires_in,
            AuthError::authorization("the device code expired before the user completed consent"),
        )
    } else {
        (
            config.interactive_timeout,
            AuthError::timeout("the interactive device authorization timed out"),
        )
    };

    let mut interval = authorization.interval;
    loop {
        if cancel.is_some_and(ConnectCancel::is_cancelled) {
            return Err(cancelled_wait());
        }
        // RFC 8628 §3.5: wait one interval before every request, including the
        // first. No poll may land on or past a bound.
        if clock.now().saturating_add(interval) >= bound {
            return Err(expired);
        }
        let interrupted = match cancel {
            Some(cancel) => clock.sleep_cancellable(interval, cancel),
            None => {
                clock.sleep(interval);
                false
            }
        };
        if interrupted {
            return Err(cancelled_wait());
        }

        let mut request = FormRequest {
            url: token_endpoint.to_owned(),
            fields: vec![
                ("grant_type".to_owned(), DEVICE_GRANT_TYPE.to_owned()),
                (
                    "device_code".to_owned(),
                    authorization.device_code.expose().clone(),
                ),
                ("client_id".to_owned(), client_id.to_owned()),
            ],
            basic_authorization: None,
        };
        // The DBC window aborts a stalled token POST promptly instead of
        // leaving the poll to wait out the whole-exchange deadline.
        let response = transport
            .post_form_with_cancel(
                &mut request,
                config.http_timeout,
                cancel.map(|cancel| cancel as &dyn ExchangeCancel),
            )
            .map_err(|error| {
                AuthError::transport(format!(
                    "the OAuth2 device token request failed: {}",
                    error.message
                ))
            })?;
        if cancel.is_some_and(ConnectCancel::is_cancelled) {
            return Err(cancelled_wait());
        }

        match parse_poll_response(&response, &config.token_response_fields)? {
            PollOutcome::Pending => {}
            PollOutcome::SlowDown => interval = interval.saturating_add(SLOW_DOWN_INCREMENT),
            PollOutcome::Token(token) => return Ok(token),
        }
    }
}

/// One poll's meaning.
#[derive(Debug)]
enum PollOutcome {
    /// `authorization_pending`: keep polling at the current interval.
    Pending,
    /// `slow_down`: add five seconds and keep polling.
    SlowDown,
    /// A token response.
    Token(AccessToken),
}

fn parse_poll_response(
    response: &HttpResponse,
    fields: &TokenResponseFields,
) -> Result<PollOutcome, AuthError> {
    reject_redirect(response.status)?;
    {
        let parsed = ZeroizingValue::parse(response.body.as_slice()).ok();
        let error_code = parsed.as_ref().and_then(|value| value.string("error"));

        if !(200..300).contains(&response.status) {
            return match error_code {
                Some("authorization_pending") => Ok(PollOutcome::Pending),
                Some("slow_down") => Ok(PollOutcome::SlowDown),
                Some(code) => Err(device_error(code)),
                None => Err(AuthError::protocol(format!(
                    "the OAuth2 device token endpoint returned HTTP {} without an OAuth error",
                    response.status
                ))),
            };
        }

        if let Some(code) = error_code {
            return match code {
                "authorization_pending" => Ok(PollOutcome::Pending),
                "slow_down" => Ok(PollOutcome::SlowDown),
                other => Err(device_error(other)),
            };
        }
    }

    token::parse_token_response(response, fields).map(PollOutcome::Token)
}

/// Any terminal OAuth error is `28000`, classified by the code only.
fn device_error(code: &str) -> AuthError {
    AuthError::authorization(format!(
        "the authorization server rejected the device grant: {code}"
    ))
}

/// A DBC cancel abandons the interactive device wait as `HY008`.
fn cancelled_wait() -> AuthError {
    AuthError::timeout("the interactive device authorization was cancelled")
}

/// A device-flow URI may be opened only when it is `https://` and carries no
/// whitespace or control character (SEC006-device-code-uri-scheme-check).
fn valid_verification_uri(uri: &str) -> bool {
    let bytes = uri.as_bytes();
    bytes.len() >= 8
        && bytes[..8].eq_ignore_ascii_case(b"https://")
        && !uri
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

fn parse_authorization_response(response: &HttpResponse) -> Result<DeviceAuthorization, AuthError> {
    reject_redirect(response.status)?;
    if !(200..300).contains(&response.status) {
        if let Ok(mut value) = ZeroizingValue::parse(response.body.as_slice())
            && let Some(mut code) = value.take_string("error")
        {
            let error = device_error(&code);
            code.zeroize();
            return Err(error);
        }
        return Err(AuthError::protocol(format!(
            "the OAuth2 device authorization endpoint returned HTTP {}",
            response.status
        )));
    }

    let mut value = ZeroizingValue::parse(response.body.as_slice())
        .map_err(|_| AuthError::protocol("the device authorization response is not valid JSON"))?;
    let object = value.as_object_mut().ok_or_else(|| {
        AuthError::protocol("the device authorization response is not a JSON object")
    })?;

    let device_code = required_secret(object, "device_code")?;
    let user_code = required_secret(object, "user_code")?;
    let verification_uri = required_secret(object, "verification_uri")?;
    let expires_in = positive_seconds(object, "expires_in")?.ok_or_else(|| {
        AuthError::protocol(
            "the device authorization response is missing the required 'expires_in' field",
        )
    })?;
    let interval = positive_seconds(object, "interval")?.unwrap_or(DEFAULT_INTERVAL);

    Ok(DeviceAuthorization {
        device_code,
        user_code,
        verification_uri,
        verification_uri_complete: optional_secret(object, "verification_uri_complete"),
        expires_in,
        interval,
    })
}

fn required_secret(
    object: &mut Map<String, Value>,
    field: &str,
) -> Result<Secret<String>, AuthError> {
    match take_string_from_object(object, field) {
        Some(text) if !text.is_empty() => Ok(Secret::new(text)),
        Some(mut text) => {
            text.zeroize();
            Err(AuthError::protocol(format!(
                "the device authorization response is missing the required '{field}' field"
            )))
        }
        None => Err(AuthError::protocol(format!(
            "the device authorization response is missing the required '{field}' field"
        ))),
    }
}

fn optional_secret(object: &mut Map<String, Value>, field: &str) -> Option<Secret<String>> {
    match take_string_from_object(object, field) {
        Some(text) if !text.is_empty() => Some(Secret::new(text)),
        Some(mut text) => {
            text.zeroize();
            None
        }
        None => None,
    }
}

fn positive_seconds(
    object: &Map<String, Value>,
    field: &str,
) -> Result<Option<Duration>, AuthError> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => match number.as_u64() {
            Some(seconds) if seconds > 0 => Ok(Some(Duration::from_secs(seconds))),
            _ => Err(AuthError::protocol(format!(
                "the device authorization response '{field}' is not a positive integer"
            ))),
        },
        Some(_) => Err(AuthError::protocol(format!(
            "the device authorization response '{field}' is not a positive integer"
        ))),
    }
}

/// A headless presenter for tests and the conformance harness.
pub struct ScriptedDeviceCodePresenter {
    fail: bool,
    prompts: Mutex<Vec<DeviceCodePrompt>>,
}

impl Default for ScriptedDeviceCodePresenter {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedDeviceCodePresenter {
    /// A presenter that records every prompt and returns immediately.
    pub fn new() -> Self {
        Self {
            fail: false,
            prompts: Mutex::new(Vec::new()),
        }
    }

    /// A presenter whose `present` fails (`HY000`).
    pub fn failing() -> Self {
        Self {
            fail: true,
            ..Self::new()
        }
    }

    /// Every prompt this presenter observed, in order.
    pub fn presented(&self) -> Vec<DeviceCodePrompt> {
        self.prompts.lock_recover().clone()
    }
}

impl DeviceCodePresenter for ScriptedDeviceCodePresenter {
    fn present(&self, prompt: &DeviceCodePrompt) -> Result<(), AuthError> {
        if self.fail {
            return Err(AuthError::protocol(
                "the scripted device-code presenter was configured to fail",
            ));
        }
        self.prompts.lock_recover().push(prompt.clone());
        Ok(())
    }

    fn dismiss(&self) {}
}

impl DeviceCodePresenter for Arc<ScriptedDeviceCodePresenter> {
    fn present(&self, prompt: &DeviceCodePrompt) -> Result<(), AuthError> {
        (**self).present(prompt)
    }

    fn dismiss(&self) {
        (**self).dismiss();
    }
}

/// A clock that advances on `sleep` without waiting.
pub struct ScriptedDeviceCodeClock {
    now: Mutex<Duration>,
    sleeps: Mutex<Vec<Duration>>,
}

impl Default for ScriptedDeviceCodeClock {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedDeviceCodeClock {
    /// A clock starting at zero.
    pub fn new() -> Self {
        Self {
            now: Mutex::new(Duration::ZERO),
            sleeps: Mutex::new(Vec::new()),
        }
    }

    /// Every requested wait, in order.
    pub fn sleeps(&self) -> Vec<Duration> {
        self.sleeps.lock_recover().clone()
    }

    /// The advanced monotonic time.
    pub fn now(&self) -> Duration {
        *self.now.lock_recover()
    }
}

impl DeviceCodeClock for ScriptedDeviceCodeClock {
    fn now(&self) -> Duration {
        ScriptedDeviceCodeClock::now(self)
    }

    fn sleep(&self, interval: Duration) {
        self.sleeps.lock_recover().push(interval);
        let mut now = self.now.lock_recover();
        *now = now.saturating_add(interval);
    }
}

impl DeviceCodeClock for Arc<ScriptedDeviceCodeClock> {
    fn now(&self) -> Duration {
        (**self).now()
    }

    fn sleep(&self, interval: Duration) {
        (**self).sleep(interval)
    }
}

/// Test seam: the presenter the device flow uses instead of a message box.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_PRESENTER: Mutex<Option<Arc<ScriptedDeviceCodePresenter>>> = Mutex::new(None);
/// Test seam: the clock the device flow uses instead of a real sleep.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_CLOCK: Mutex<Option<Arc<ScriptedDeviceCodeClock>>> = Mutex::new(None);

/// Install a scripted device-code presenter and return a handle the caller
/// keeps to inspect what it recorded.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_device_code_presenter(
    presenter: ScriptedDeviceCodePresenter,
) -> Arc<ScriptedDeviceCodePresenter> {
    let presenter = Arc::new(presenter);
    *SCRIPTED_PRESENTER.lock_recover() = Some(Arc::clone(&presenter));
    presenter
}

/// Remove and return the installed scripted device-code presenter, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_device_code_presenter() -> Option<Arc<ScriptedDeviceCodePresenter>> {
    SCRIPTED_PRESENTER.lock_recover().take()
}

/// Install a scripted device-code clock and return a handle the caller keeps to
/// inspect what it recorded.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_device_code_clock(
    clock: ScriptedDeviceCodeClock,
) -> Arc<ScriptedDeviceCodeClock> {
    let clock = Arc::new(clock);
    *SCRIPTED_CLOCK.lock_recover() = Some(Arc::clone(&clock));
    clock
}

/// Remove and return the installed scripted device-code clock, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_device_code_clock() -> Option<Arc<ScriptedDeviceCodeClock>> {
    SCRIPTED_CLOCK.lock_recover().take()
}

/// The installed scripted presenter, captured into an environment's seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_presenter() -> Option<Arc<ScriptedDeviceCodePresenter>> {
    SCRIPTED_PRESENTER.lock_recover().clone()
}

/// The installed scripted clock, captured into an environment's seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_clock() -> Option<Arc<ScriptedDeviceCodeClock>> {
    SCRIPTED_CLOCK.lock_recover().clone()
}

/// The presenter the flow uses: the captured scripted one, otherwise the Win32
/// message box.
pub(crate) fn presenter_with(
    scripted: Option<Arc<ScriptedDeviceCodePresenter>>,
) -> Box<dyn DeviceCodePresenter> {
    match scripted {
        Some(presenter) => Box::new(presenter),
        None => Box::new(SystemDeviceCodePresenter::new()),
    }
}

/// The clock seam: the captured scripted clock, or `None` so production starts
/// its clock when the device authorization response arrives.
pub(crate) fn clock_with(
    scripted: Option<Arc<ScriptedDeviceCodeClock>>,
) -> Option<Box<dyn DeviceCodeClock>> {
    scripted.map(|clock| Box::new(clock) as Box<dyn DeviceCodeClock>)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oauth::browser::ScriptedBrowser;
    use crate::oauth::cache::{CacheEntry, CacheKey, TokenCache};
    use crate::oauth::config::Flow;
    use crate::oauth::http::{DeviceAuthorizationMode, HttpError, ScriptedTransport, TokenMode};
    use crate::odbc::auth::{DeviceFlowSeams, acquire_oauth2};
    use crate::setup_engine::dsn::ConnectionString;
    use flex_odbc_proto::{OAuth2Flow, OAuth2Provider};
    use zeroize::Zeroizing;

    fn device_provider(interactive_ms: u64) -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowDeviceCode as i32,
            default_client_id: "client".to_owned(),
            device_authorization_endpoint: "https://device.example/device".to_owned(),
            token_endpoint: "https://token.example/token".to_owned(),
            default_scope: "read write".to_owned(),
            http_timeout_ms: 2000,
            interactive_timeout_ms: interactive_ms,
            ..Default::default()
        }
    }

    fn device_config(interactive_ms: u64) -> OAuth2Config {
        parse(&device_provider(interactive_ms), "")
    }

    fn parse(provider: &OAuth2Provider, host: &str) -> OAuth2Config {
        OAuth2Config::from_provider(
            provider,
            &ConnectionString::parse(host).expect("connection string"),
        )
        .expect("config")
    }

    fn scripted(mode: DeviceAuthorizationMode, token: TokenMode) -> ScriptedTransport {
        ScriptedTransport::new()
            .device_authorization(mode)
            .token(token)
    }

    fn runner<'a>(
        presenter: &'a ScriptedDeviceCodePresenter,
        clock: &'a ScriptedDeviceCodeClock,
        browser: &'a ScriptedBrowser,
    ) -> DeviceRunner<'a> {
        DeviceRunner {
            presenter,
            clock: Some(clock),
            browser,
            cancel: None,
        }
    }

    /// Run the whole flow through `acquire_oauth2` with a local cache.
    fn acquire(
        config: &OAuth2Config,
        transport: &ScriptedTransport,
        presenter: &ScriptedDeviceCodePresenter,
        clock: &ScriptedDeviceCodeClock,
        browser: &ScriptedBrowser,
    ) -> Result<crate::odbc::auth::ResolvedAuth, AuthError> {
        acquire_with_cache(
            config,
            transport,
            &TokenCache::new(),
            0,
            true,
            presenter,
            clock,
            browser,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn acquire_with_cache(
        config: &OAuth2Config,
        transport: &ScriptedTransport,
        cache: &TokenCache,
        now: u64,
        allow_interactive: bool,
        presenter: &ScriptedDeviceCodePresenter,
        clock: &ScriptedDeviceCodeClock,
        browser: &ScriptedBrowser,
    ) -> Result<crate::odbc::auth::ResolvedAuth, AuthError> {
        let seams = DeviceFlowSeams {
            presenter,
            clock: Some(clock),
            browser,
        };
        acquire_oauth2(
            config,
            transport,
            cache,
            now,
            None,
            allow_interactive,
            &crate::odbc::auth::AcquisitionSeams {
                interactive: None,
                device: Some(seams),
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        )
        .map(|acquisition| acquisition.auth)
    }

    fn authorization(config: &OAuth2Config, transport: &ScriptedTransport) -> DeviceAuthorization {
        request_authorization(config, transport, "https://device.example/device")
            .expect("device authorization")
    }

    /// The token-endpoint requests only (the device authorization request also
    /// POSTs to a different URL).
    fn polls(transport: &ScriptedTransport) -> Vec<crate::oauth::http::RecordedHttpRequest> {
        transport
            .requests()
            .into_iter()
            .filter(|request| request.url == "https://token.example/token")
            .collect()
    }

    #[test]
    fn device_authorization_request_posts_client_id_and_scope() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let authorization = authorization(&config, &transport);
        assert_eq!(authorization.interval, Duration::from_secs(5));

        let requests = transport.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://device.example/device");
        assert_eq!(request.field("client_id"), Some("client"));
        assert_eq!(request.field("scope"), Some("read write"));
        assert!(!request.has_field("client_secret"));
        assert!(!request.has_field("code_verifier"));
        assert!(!request.has_field("redirect_uri"));
    }

    #[test]
    fn device_authorization_response_requires_device_code_user_code_verification_uri_and_expires_in()
     {
        for mode in [
            DeviceAuthorizationMode::MissingDeviceCode,
            DeviceAuthorizationMode::MissingUserCode,
            DeviceAuthorizationMode::MissingVerificationUri,
            DeviceAuthorizationMode::MissingExpiresIn,
        ] {
            let config = device_config(300_000);
            let transport = ScriptedTransport::new().device_authorization(mode);
            let error = request_authorization(&config, &transport, "https://device.example/device")
                .expect_err("missing required field");
            assert_eq!(error.sql_state, "HY000", "{mode:?}");
        }
    }

    #[test]
    fn device_authorization_interval_defaults_to_5() {
        let config = device_config(300_000);
        let transport =
            ScriptedTransport::new().device_authorization(DeviceAuthorizationMode::Minimal);
        let authorization = authorization(&config, &transport);
        assert_eq!(authorization.interval, Duration::from_secs(5));
        assert!(authorization.verification_uri_complete.is_none());
        assert_eq!(authorization.expires_in, Duration::from_secs(3600));
    }

    #[test]
    fn device_authorization_network_or_tls_failure_is_08001() {
        let config = device_config(300_000);
        let transport =
            ScriptedTransport::new().device_authorization(DeviceAuthorizationMode::Timeout);
        let error = request_authorization(&config, &transport, "https://device.example/device")
            .expect_err("timeout");
        assert_eq!(error.sql_state, "08001");
    }

    #[test]
    fn device_authorization_oauth_error_is_28000() {
        let config = device_config(300_000);
        let transport =
            ScriptedTransport::new().device_authorization(DeviceAuthorizationMode::OAuthError);
        let error = request_authorization(&config, &transport, "https://device.example/device")
            .expect_err("oauth error");
        assert_eq!(error.sql_state, "28000");
        assert!(
            error.message.contains("invalid_client"),
            "{}",
            error.message
        );
    }

    #[test]
    fn redirect_status_is_protocol_error() {
        struct RedirectTransport {
            requests: Mutex<Vec<String>>,
        }

        impl HttpTransport for RedirectTransport {
            fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
                panic!("the device flow must not GET")
            }

            fn post_form(
                &self,
                request: &mut FormRequest,
                _: Duration,
            ) -> Result<HttpResponse, HttpError> {
                self.requests.lock_recover().push(request.url.clone());
                Ok(HttpResponse {
                    status: 307,
                    headers: Vec::new(),
                    body: Zeroizing::new(br#"{"error":"authorization_pending"}"#.to_vec()),
                })
            }
        }

        let config = device_config(300_000);
        let transport = RedirectTransport {
            requests: Mutex::new(Vec::new()),
        };
        let error = request_authorization(&config, &transport, "https://device.example/device")
            .expect_err("a redirect to the device authorization POST is a protocol error");
        assert_eq!(error.sql_state, "HY000");
        assert_eq!(
            transport.requests.lock_recover().len(),
            1,
            "one device authorization request"
        );

        let transport = RedirectTransport {
            requests: Mutex::new(Vec::new()),
        };
        let authorization = DeviceAuthorization {
            device_code: Secret::new("device-code-sentinel".to_owned()),
            user_code: Secret::new("ABCD-1234".to_owned()),
            verification_uri: Secret::new("https://verify.example/device".to_owned()),
            verification_uri_complete: None,
            expires_in: Duration::from_secs(3600),
            interval: Duration::from_secs(5),
        };
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        let error = poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect_err("a redirect to the device token poll is a protocol error");
        assert_eq!(error.sql_state, "HY000");
        assert_eq!(
            transport.requests.lock_recover().len(),
            1,
            "one device token poll"
        );
    }

    #[test]
    fn device_poll_uses_the_device_code_grant_and_client_id() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect("token");

        let polls = polls(&transport);
        assert_eq!(polls.len(), 1);
        let poll = &polls[0];
        assert_eq!(poll.field("grant_type"), Some(DEVICE_GRANT_TYPE));
        assert_eq!(poll.field("client_id"), Some("client"));
        assert!(poll.has_field("device_code"));
        assert_eq!(poll.field("device_code"), None);
        assert!(poll.secret_fields.iter().any(|name| name == "device_code"));
    }

    #[test]
    fn device_poll_waits_interval_before_the_first_request_and_between_requests() {
        let config = device_config(300_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DevicePendingThenSuccess,
        );
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect("token");
        assert_eq!(
            clock.sleeps(),
            vec![Duration::from_secs(5), Duration::from_secs(5)]
        );
    }

    #[test]
    fn authorization_pending_keeps_polling() {
        let config = device_config(300_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DevicePendingThenSuccess,
        );
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect("token");
        assert_eq!(
            polls(&transport).len(),
            2,
            "pending is followed by a second poll"
        );
    }

    #[test]
    fn slow_down_adds_5_seconds_to_the_interval() {
        let config = device_config(300_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DeviceSlowDownThenSuccess,
        );
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect("token");
        assert_eq!(
            clock.sleeps(),
            vec![
                Duration::from_secs(5),
                Duration::from_secs(10),
                Duration::from_secs(10),
            ]
        );
        assert_eq!(polls(&transport).len(), 3);
    }

    #[test]
    fn access_denied_is_28000() {
        let config = device_config(300_000);
        let transport = scripted(DeviceAuthorizationMode::Success, TokenMode::AccessDenied);
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        let error = poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect_err("access denied");
        assert_eq!(error.sql_state, "28000");
        assert_eq!(polls(&transport).len(), 1);
    }

    #[test]
    fn expired_token_is_28000() {
        let config = device_config(300_000);
        let transport = scripted(DeviceAuthorizationMode::Success, TokenMode::ExpiredToken);
        let authorization = authorization(&config, &transport);
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        let error = poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect_err("expired_token");
        assert_eq!(error.sql_state, "28000");
        assert_eq!(polls(&transport).len(), 1);
    }

    fn short_authorization(expires_in: Duration) -> DeviceAuthorization {
        DeviceAuthorization {
            device_code: Secret::new("device-code-value".to_owned()),
            user_code: Secret::new("USER-CODE".to_owned()),
            verification_uri: Secret::new("https://verify.example/device".to_owned()),
            verification_uri_complete: None,
            expires_in,
            interval: Duration::from_secs(5),
        }
    }

    #[test]
    fn device_code_expiry_stops_polling_as_28000() {
        let config = device_config(300_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DevicePendingThenSuccess,
        );
        let authorization = short_authorization(Duration::from_secs(8));
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        let error = poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect_err("expired");
        assert_eq!(error.sql_state, "28000");
        assert_eq!(
            polls(&transport).len(),
            1,
            "no poll is sent past the expiry bound"
        );
    }

    #[test]
    fn interactive_timeout_stops_polling_as_hy008() {
        let config = device_config(7_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DevicePendingThenSuccess,
        );
        let authorization = short_authorization(Duration::from_secs(3600));
        let (presenter, clock, browser) = (
            ScriptedDeviceCodePresenter::new(),
            ScriptedDeviceCodeClock::new(),
            ScriptedBrowser::new(),
        );
        let error = poll(
            &config,
            &transport,
            "https://token.example/token",
            &authorization,
            &runner(&presenter, &clock, &browser),
        )
        .expect_err("interactive timeout");
        assert_eq!(error.sql_state, "HY008");
        assert_eq!(polls(&transport).len(), 1);
        assert!(clock.now() < Duration::from_secs(15));
    }

    #[test]
    fn device_token_requires_access_token_and_bearer_type() {
        for mode in [
            TokenMode::NonBearerType,
            TokenMode::DeviceMalformedError,
            TokenMode::MalformedToken,
        ] {
            let config = device_config(300_000);
            let transport = scripted(DeviceAuthorizationMode::Success, mode);
            let authorization = authorization(&config, &transport);
            let (presenter, clock, browser) = (
                ScriptedDeviceCodePresenter::new(),
                ScriptedDeviceCodeClock::new(),
                ScriptedBrowser::new(),
            );
            let error = poll(
                &config,
                &transport,
                "https://token.example/token",
                &authorization,
                &runner(&presenter, &clock, &browser),
            )
            .expect_err("malformed token");
            assert_eq!(error.sql_state, "HY000", "{mode:?}");
        }

        // A success status without an access token is HY000.
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(br#"{"token_type":"Bearer"}"#.to_vec()),
        };
        let error = parse_poll_response(&response, &TokenResponseFields::default())
            .expect_err("missing access token");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn token_response_renamed_fields_are_parsed_for_the_device_poll() {
        let fields = TokenResponseFields {
            access_token: "renamed_access_token".to_owned(),
            token_type: "renamed_token_type".to_owned(),
            expires_in: "renamed_expires_in".to_owned(),
            refresh_token: "renamed_refresh_token".to_owned(),
            scope: "renamed_scope".to_owned(),
            expiry_mode: crate::oauth::config::ExpiryMode::RelativeSeconds,
        };
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"renamed_access_token":"access","renamed_token_type":"Bearer","renamed_expires_in":"3600","renamed_refresh_token":"refresh","renamed_scope":"read"}"#.to_vec(),
            ),
        };
        match parse_poll_response(&response, &fields).expect("renamed poll") {
            PollOutcome::Token(token) => {
                assert_eq!(token.access_token.expose(), "access");
                assert_eq!(token.expires_in, Some(3600));
                assert_eq!(
                    token
                        .refresh_token
                        .as_ref()
                        .map(|token| token.expose().as_str()),
                    Some("refresh")
                );
                assert_eq!(token.scope.as_deref(), Some("read"));
            }
            outcome => panic!("expected a token outcome: {outcome:?}"),
        }
    }

    #[test]
    fn device_token_caches_under_the_device_code_flow() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let cache = TokenCache::new();
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();

        let first = acquire_with_cache(
            &config, &transport, &cache, 0, true, &presenter, &clock, &browser,
        )
        .expect("first acquisition");
        let second = acquire_with_cache(
            &config, &transport, &cache, 0, true, &presenter, &clock, &browser,
        )
        .expect("second acquisition");
        assert_eq!(first, second, "the cached token is reused");
        assert_eq!(
            transport.requests().len(),
            2,
            "one device authorization and one poll"
        );

        let device = CacheKey::new(
            "https://token.example/token",
            "client",
            "read write",
            Flow::DeviceCode,
            None,
            None,
        );
        let authorization_code = CacheKey::new(
            "https://token.example/token",
            "client",
            "read write",
            Flow::AuthorizationCode,
            None,
            None,
        );
        assert_ne!(device, authorization_code);
    }

    #[test]
    fn device_refresh_token_refreshes_silently() {
        let config = parse(&device_provider(300_000), "OAuth2RefreshToken=seed-refresh");
        let key = CacheKey::new(
            "https://token.example/token",
            "client",
            "read write",
            Flow::DeviceCode,
            None,
            None,
        );
        let cache = TokenCache::new();
        cache.insert(key, CacheEntry::test(10, Some("cached-refresh")));

        let transport = ScriptedTransport::new();
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        acquire_with_cache(
            &config, &transport, &cache, 100, false, &presenter, &clock, &browser,
        )
        .expect("silent refresh");

        assert!(presenter.presented().is_empty());
        let requests = transport.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
        assert!(requests[0].has_field("refresh_token"));
    }

    #[test]
    fn device_flow_values_never_appear_in_a_diagnostic() {
        let config = device_config(300_000);
        let transport = scripted(
            DeviceAuthorizationMode::Success,
            TokenMode::DeviceMalformedError,
        );
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        let error = acquire(&config, &transport, &presenter, &clock, &browser)
            .expect_err("malformed token");

        let prompt = presenter.presented().remove(0);
        let values = [
            prompt.user_code.expose().clone(),
            prompt.verification_uri.expose().clone(),
            prompt
                .verification_uri_complete
                .as_ref()
                .expect("complete URI")
                .expose()
                .clone(),
        ];
        let requests = format!("{:?}", transport.requests());
        let prompt_debug = format!("{prompt:?}");
        for value in values {
            assert!(!error.message.contains(&value), "{}", error.message);
            assert!(!requests.contains(&value), "{requests}");
            assert!(!prompt_debug.contains(&value), "{prompt_debug}");
        }
        assert!(!error.message.contains("scripted-device-code"));
    }

    #[test]
    fn presenter_shows_user_code_and_verification_uri() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        acquire(&config, &transport, &presenter, &clock, &browser).expect("token");

        let prompts = presenter.presented();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].user_code.expose(), "ABCD-1234");
        assert_eq!(
            prompts[0].verification_uri.expose(),
            "https://verify.flex-odbc.test/device"
        );
        assert!(prompts[0].expires_in > Duration::ZERO);
    }

    #[test]
    fn verification_uri_complete_launches_the_browser() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        acquire(&config, &transport, &presenter, &clock, &browser).expect("token");

        let complete = presenter.presented()[0]
            .verification_uri_complete
            .as_ref()
            .expect("complete URI")
            .expose()
            .clone();
        let launched = browser.launched();
        assert_eq!(launched.len(), 1);
        assert_eq!(launched[0].url, complete);
    }

    #[test]
    fn presenter_failure_is_hy000() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let presenter = ScriptedDeviceCodePresenter::failing();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        let error = acquire(&config, &transport, &presenter, &clock, &browser)
            .expect_err("presenter failure");
        assert_eq!(error.sql_state, "HY000");
        assert!(
            polls(&transport).is_empty(),
            "no poll starts before the prompt renders"
        );
    }

    #[test]
    fn verification_uri_complete_launch_failure_falls_back_to_the_base_uri() {
        let config = device_config(300_000);
        let transport = ScriptedTransport::new();
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::failing();
        acquire(&config, &transport, &presenter, &clock, &browser)
            .expect("a failed launch is not fatal");
        assert_eq!(presenter.presented().len(), 1);
        assert_eq!(polls(&transport).len(), 1);
    }

    #[test]
    fn parsed_device_authorization_secrets_stay_secret_and_redacted() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"device_code":"device-sentinel","user_code":"user-sentinel","verification_uri":"https://verify.example/device-sentinel","verification_uri_complete":"https://verify.example/device?user_code=user-sentinel","expires_in":3600,"interval":5,"id_token":"id-token-sentinel"}"#.to_vec(),
            ),
        };
        let authorization = parse_authorization_response(&response).expect("device authorization");
        let device_code: &Secret<String> = &authorization.device_code;
        assert_eq!(device_code.expose(), "device-sentinel");
        let user_code: &Secret<String> = &authorization.user_code;
        assert_eq!(user_code.expose(), "user-sentinel");
        let verification_uri: &Secret<String> = &authorization.verification_uri;
        assert_eq!(
            verification_uri.expose(),
            "https://verify.example/device-sentinel"
        );
        let verification_uri_complete: &Option<Secret<String>> =
            &authorization.verification_uri_complete;
        assert_eq!(
            verification_uri_complete
                .as_ref()
                .expect("complete URI")
                .expose(),
            "https://verify.example/device?user_code=user-sentinel"
        );
        let rendered = format!("{authorization:?}");
        assert!(rendered.contains("Secret(***)"), "{rendered}");
        for sentinel in ["device-sentinel", "user-sentinel", "id-token-sentinel"] {
            assert!(!rendered.contains(sentinel), "{rendered}");
        }
    }

    #[test]
    fn parsed_device_poll_token_secrets_stay_secret_and_redacted() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"access_token":"access-sentinel","token_type":"Bearer","refresh_token":"refresh-sentinel","id_token":"id-token-sentinel"}"#.to_vec(),
            ),
        };
        let outcome =
            parse_poll_response(&response, &TokenResponseFields::default()).expect("poll outcome");
        let rendered = format!("{outcome:?}");
        assert!(rendered.contains("Secret(***)"), "{rendered}");
        for sentinel in ["access-sentinel", "refresh-sentinel", "id-token-sentinel"] {
            assert!(!rendered.contains(sentinel), "{rendered}");
        }
        let PollOutcome::Token(token) = outcome else {
            panic!("expected a token outcome");
        };
        let access_token: &Secret<String> = &token.access_token;
        assert_eq!(access_token.expose(), "access-sentinel");
        let refresh_token: &Option<Secret<String>> = &token.refresh_token;
        assert_eq!(
            refresh_token.as_ref().expect("refresh token").expose(),
            "refresh-sentinel"
        );
    }

    fn authorization_with(
        verification_uri: &str,
        verification_uri_complete: Option<&str>,
    ) -> DeviceAuthorization {
        DeviceAuthorization {
            device_code: Secret::new("device-code-value".to_owned()),
            user_code: Secret::new("ABCD-1234".to_owned()),
            verification_uri: Secret::new(verification_uri.to_owned()),
            verification_uri_complete: verification_uri_complete
                .map(|uri| Secret::new(uri.to_owned())),
            expires_in: Duration::from_secs(3600),
            interval: Duration::from_secs(5),
        }
    }

    #[test]
    fn non_https_verification_uri_complete_skips_the_browser_launch() {
        let config = device_config(300_000);
        for complete in [
            "file:///tmp/device",
            "javascript:alert(1)",
            "http://verify.example/device?user_code=ABCD-1234",
            "",
            "https:",
            "https:/",
        ] {
            let transport = ScriptedTransport::new();
            let authorization = authorization_with("https://verify.example/device", Some(complete));
            let (presenter, clock, browser) = (
                ScriptedDeviceCodePresenter::new(),
                ScriptedDeviceCodeClock::new(),
                ScriptedBrowser::new(),
            );
            poll(
                &config,
                &transport,
                "https://token.example/token",
                &authorization,
                &runner(&presenter, &clock, &browser),
            )
            .expect("token");
            assert!(browser.launched().is_empty(), "{complete}");
            let prompts = presenter.presented();
            assert_eq!(prompts.len(), 1, "{complete}");
            assert_eq!(
                prompts[0].verification_uri.expose(),
                "https://verify.example/device"
            );
            assert_eq!(prompts[0].user_code.expose(), "ABCD-1234");
            assert_eq!(polls(&transport).len(), 1, "{complete}");
        }
    }

    #[test]
    fn non_https_verification_uri_skips_the_browser_launch() {
        let config = device_config(300_000);
        for base in [
            "http://verify.example/device",
            "file:///tmp/device",
            "",
            "https:",
            "https:/",
        ] {
            let transport = ScriptedTransport::new();
            let complete = "https://verify.example/device?user_code=ABCD-1234";
            let authorization = authorization_with(base, Some(complete));
            let (presenter, clock, browser) = (
                ScriptedDeviceCodePresenter::new(),
                ScriptedDeviceCodeClock::new(),
                ScriptedBrowser::new(),
            );
            poll(
                &config,
                &transport,
                "https://token.example/token",
                &authorization,
                &runner(&presenter, &clock, &browser),
            )
            .expect("token");
            assert!(browser.launched().is_empty(), "{base}");
            let prompts = presenter.presented();
            assert_eq!(prompts.len(), 1, "{base}");
            assert_eq!(prompts[0].verification_uri.expose(), base);
            assert_eq!(prompts[0].user_code.expose(), "ABCD-1234");
            assert_eq!(polls(&transport).len(), 1, "{base}");
        }
    }

    #[test]
    fn verification_uri_with_whitespace_or_control_skips_the_browser_launch() {
        let config = device_config(300_000);
        let valid_complete = "https://verify.example/device?user_code=ABCD-1234";
        let cases: Vec<(String, Option<String>)> = [" ", "\t", "\n", "\r", "\0", "\x1f"]
            .into_iter()
            .flat_map(|character| {
                [
                    (
                        "https://verify.example/device".to_owned(),
                        Some(format!(
                            "https://verify.example/device?user_code=AB{character}CD"
                        )),
                    ),
                    (
                        format!("https://verify.example/device{character}"),
                        Some(valid_complete.to_owned()),
                    ),
                ]
            })
            .collect();
        assert_eq!(cases.len(), 12);
        for (base, complete) in cases {
            let transport = ScriptedTransport::new();
            let authorization = authorization_with(&base, complete.as_deref());
            let (presenter, clock, browser) = (
                ScriptedDeviceCodePresenter::new(),
                ScriptedDeviceCodeClock::new(),
                ScriptedBrowser::new(),
            );
            poll(
                &config,
                &transport,
                "https://token.example/token",
                &authorization,
                &runner(&presenter, &clock, &browser),
            )
            .expect("token");
            assert!(browser.launched().is_empty(), "{base:?} {complete:?}");
            let prompts = presenter.presented();
            assert_eq!(prompts.len(), 1, "{base:?} {complete:?}");
            assert_eq!(prompts[0].verification_uri.expose(), &base);
            assert_eq!(polls(&transport).len(), 1, "{base:?} {complete:?}");
        }
    }

    #[test]
    fn uppercase_https_verification_uri_is_accepted() {
        let config = device_config(300_000);
        for scheme in ["HTTPS://", "HtTpS://"] {
            let complete = format!("{scheme}verify.example/device?user_code=ABCD-1234");
            let transport = ScriptedTransport::new();
            let authorization =
                authorization_with("https://verify.example/device", Some(&complete));
            let (presenter, clock, browser) = (
                ScriptedDeviceCodePresenter::new(),
                ScriptedDeviceCodeClock::new(),
                ScriptedBrowser::new(),
            );
            poll(
                &config,
                &transport,
                "https://token.example/token",
                &authorization,
                &runner(&presenter, &clock, &browser),
            )
            .expect("token");
            let launched = browser.launched();
            assert_eq!(launched.len(), 1, "{scheme}");
            assert_eq!(launched[0].url, complete);
            assert_eq!(presenter.presented().len(), 1);
            assert_eq!(polls(&transport).len(), 1);
        }
    }

    #[test]
    fn minimal_response_without_complete_uri_does_not_launch() {
        let config = device_config(300_000);
        let transport =
            ScriptedTransport::new().device_authorization(DeviceAuthorizationMode::Minimal);
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        acquire(&config, &transport, &presenter, &clock, &browser).expect("token");
        assert!(browser.launched().is_empty());
        assert_eq!(presenter.presented().len(), 1);
        assert_eq!(polls(&transport).len(), 1);
    }

    struct DeviceJsonTransport {
        device_body: String,
        token_body: String,
    }

    impl HttpTransport for DeviceJsonTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("the device flow must not GET")
        }

        fn post_form(
            &self,
            request: &mut FormRequest,
            _: Duration,
        ) -> Result<HttpResponse, HttpError> {
            let body = if request.url == "https://device.example/device" {
                self.device_body.clone()
            } else {
                self.token_body.clone()
            };
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(body.into_bytes()),
            })
        }
    }

    #[test]
    fn invalid_verification_uri_is_not_echoed_in_errors_or_diagnostics() {
        let config = device_config(300_000);
        let invalid = "javascript:invalid-uri-sentinel";
        let device_body = format!(
            r#"{{"device_code":"device-sentinel","user_code":"ABCD-1234","verification_uri":"{invalid}","verification_uri_complete":"{invalid}","expires_in":3600,"interval":5}}"#
        );

        // A skipped launch adds no error path: the token poll still succeeds.
        let transport = DeviceJsonTransport {
            device_body: device_body.clone(),
            token_body: r#"{"access_token":"access","token_type":"Bearer","expires_in":3600}"#
                .to_owned(),
        };
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        let seams = DeviceFlowSeams {
            presenter: &presenter,
            clock: Some(&clock),
            browser: &browser,
        };
        let acquisition = acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            true,
            &crate::odbc::auth::AcquisitionSeams {
                interactive: None,
                device: Some(seams),
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        );
        assert!(acquisition.is_ok());
        assert!(browser.launched().is_empty());
        assert_eq!(presenter.presented().len(), 1);

        // With a malformed token error, no error or debug output echoes the URI.
        let transport = DeviceJsonTransport {
            device_body,
            token_body: "not a JSON object".to_owned(),
        };
        let presenter = ScriptedDeviceCodePresenter::new();
        let clock = ScriptedDeviceCodeClock::new();
        let browser = ScriptedBrowser::new();
        let seams = DeviceFlowSeams {
            presenter: &presenter,
            clock: Some(&clock),
            browser: &browser,
        };
        let error = acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            true,
            &crate::odbc::auth::AcquisitionSeams {
                interactive: None,
                device: Some(seams),
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        )
        .err()
        .expect("malformed token");
        assert_eq!(error.sql_state, "HY000");
        assert!(!error.message.contains(invalid), "{}", error.message);
        assert!(!format!("{error:?}").contains(invalid));
        assert!(!format!("{error:?}").contains("device-sentinel"));
        assert!(browser.launched().is_empty());
    }

    #[test]
    fn parse_authorization_response_accepts_non_https_verification_uris() {
        for (base, complete) in [
            ("http://verify.example/device", "file:///tmp/device"),
            ("file:///tmp/base", "javascript:alert(1)"),
        ] {
            let body = format!(
                r#"{{"device_code":"device-code","user_code":"ABCD-1234","verification_uri":"{base}","verification_uri_complete":"{complete}","expires_in":3600}}"#
            );
            let response = HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(body.into_bytes()),
            };
            let authorization = parse_authorization_response(&response).expect("authorization");
            assert_eq!(authorization.verification_uri.expose(), base);
            assert_eq!(
                authorization
                    .verification_uri_complete
                    .as_ref()
                    .expect("complete URI")
                    .expose(),
                complete
            );
        }
    }
}
