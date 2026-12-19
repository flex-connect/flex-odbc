//! SDK conformance: the OAuth2 device authorization grant (RFC 8628).
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes plus
//! the scripted HTTP, browser, presenter, and clock seams. There is no SQL
//! Server capture; the frozen contract in
//! `docs/test-specs/phase-8/oauth-device-code.md` is the oracle. Every test
//! mutates process globals (the seams, `MOCK_SIDECAR_*`, the token cache), so
//! the suite runs with `--test-threads=1`.
//!
//! This file is the red fixture for the device-flow implementation. The seam
//! surface it assumes is the one the frozen contract names, re-exported from
//! `flex_odbc::odbc::auth` exactly like the existing browser and transport
//! seams:
//!
//! - `DeviceCodePrompt` with `user_code`, `verification_uri`,
//!   `verification_uri_complete` (all `Secret<String>`), and `expires_in`.
//! - `ScriptedDeviceCodePresenter::{new, presented}` plus
//!   `install_scripted_device_code_presenter`/`take_scripted_device_code_presenter`.
//! - `ScriptedDeviceCodeClock::{new, sleeps}` plus
//!   `install_scripted_device_code_clock`/`take_scripted_device_code_clock`.
//! - `ScriptedTransport::device_authorization(DeviceAuthorizationMode)` for the
//!   device authorization response and the device-grant variants of
//!   `TokenMode` (`DevicePendingThenSuccess`, `DeviceSlowDownThenSuccess`,
//!   `ExpiredToken`, `AccessDenied`, `DeviceMalformedError`).

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use flex_odbc::odbc::auth::{
    DeviceAuthorizationMode, DeviceCodePrompt, RecordedHttpRequest, ScriptedBrowser,
    ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter, ScriptedTransport, TokenMode,
    clear_token_cache, install_scripted_browser, install_scripted_device_code_clock,
    install_scripted_device_code_presenter, install_scripted_transport, take_scripted_browser,
    take_scripted_device_code_clock, take_scripted_device_code_presenter, take_scripted_transport,
};
use flex_odbc::setup_engine::engine::{
    DialogOutcome, ScriptedDialog, install_scripted_dialog, take_scripted_dialog,
};
use flex_odbc::setup_engine::registry::{OdbcIni, Scope};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

const SETUP_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string"}
    ]
  }]
}"#;

fn fixture(mode: &str) -> SidecarConfig {
    let sidecar = SidecarConfig::new(Path::new(MOCK));
    sidecar.set_mode(mode);
    sidecar
}

/// Clears the process-global seams before and after a test.
struct Seams;

impl Drop for Seams {
    fn drop(&mut self) {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        let _ = take_scripted_dialog();
    }
}

fn begin() -> Seams {
    let _ = take_scripted_transport();
    let _ = take_scripted_browser();
    let _ = take_scripted_device_code_presenter();
    let _ = take_scripted_device_code_clock();
    let _ = take_scripted_dialog();
    Seams
}

fn browser() -> Arc<ScriptedBrowser> {
    install_scripted_browser(ScriptedBrowser::new())
}

fn transport(mode: DeviceAuthorizationMode, token: TokenMode) -> Arc<ScriptedTransport> {
    install_scripted_transport(
        ScriptedTransport::new()
            .device_authorization(mode)
            .token(token),
    )
}

fn presenter() -> Arc<ScriptedDeviceCodePresenter> {
    install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new())
}

fn clock() -> Arc<ScriptedDeviceCodeClock> {
    install_scripted_device_code_clock(ScriptedDeviceCodeClock::new())
}

/// `SQLDriverConnect`. A prompting mode needs a non-null window handle.
fn connect(dbc: SQLHDBC, completion: SQLUSMALLINT, text: &str) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 4096];
    let mut length: SQLSMALLINT = 0;
    let window: SQLHWND = if completion == SQL_DRIVER_NOPROMPT {
        std::ptr::null_mut()
    } else {
        1234 as SQLHWND
    };
    // SAFETY: the input is NUL-terminated, the output is writable for its
    // length, and the window handle is an opaque non-null value.
    unsafe {
        SQLDriverConnect(
            dbc,
            window,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as SQLSMALLINT,
            &mut length,
            completion,
        )
    }
}

fn sql_connect(dbc: SQLHDBC, server: &str) -> SQLRETURN {
    let mut server = server.as_bytes().to_vec();
    server.push(0);
    // SAFETY: the buffer is NUL-terminated; user and authentication are null.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
        )
    }
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn count(report: &str, needle: &str) -> usize {
    report.lines().filter(|line| *line == needle).count()
}

/// The sidecar provider for the device-code flow, with a unique cache
/// partition. The connection string carries no provider keys; the sidecar
/// requires OAuth2 and supplies the provider.
fn install_device_provider(sidecar: &SidecarConfig, unique: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "device_code");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        &device_url(unique),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &token_url(unique),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "300000");
}

fn device_code(_unique: &str) -> String {
    "DSN=mock;".to_owned()
}

fn device_url(unique: &str) -> String {
    format!("https://device-{unique}.invalid/device")
}

fn token_url(unique: &str) -> String {
    format!("https://token-{unique}.invalid/token")
}

fn requests_to(transport: &ScriptedTransport, url: &str) -> Vec<RecordedHttpRequest> {
    transport
        .requests()
        .into_iter()
        .filter(|request| request.url == url)
        .collect()
}

/// The device authorization request carries `client_id` and `scope` and no
/// client secret, PKCE verifier, or redirect URI (RFC 8628 §3.1).
fn assert_device_authorization_form(request: &RecordedHttpRequest, unique: &str) {
    let client = format!("client-{unique}");
    let scope = format!("scope-{unique}");
    assert_eq!(request.method, "POST");
    assert_eq!(request.field("client_id"), Some(client.as_str()));
    assert_eq!(request.field("scope"), Some(scope.as_str()));
    assert!(!request.has_field("client_secret"), "no client secret");
    assert!(!request.has_field("code_verifier"), "no PKCE verifier");
    assert!(!request.has_field("redirect_uri"), "no redirect URI");
}

/// Each poll carries the device grant, `device_code` (by name only), and
/// `client_id` (RFC 8628 §3.4).
fn assert_poll_form(request: &RecordedHttpRequest, unique: &str) {
    let client = format!("client-{unique}");
    assert_eq!(
        request.field("grant_type"),
        Some("urn:ietf:params:oauth:grant-type:device_code")
    );
    assert_eq!(request.field("client_id"), Some(client.as_str()));
    assert!(
        request.has_field("device_code"),
        "a poll must carry device_code"
    );
    assert_eq!(
        request.field("device_code"),
        None,
        "device_code must never be stored as a plain field"
    );
    assert!(
        request
            .secret_fields
            .iter()
            .any(|name| name == "device_code"),
        "device_code belongs in secret_fields"
    );
}

fn first_prompt(presenter: &ScriptedDeviceCodePresenter) -> DeviceCodePrompt {
    let mut prompts = presenter.presented();
    assert_eq!(
        prompts.len(),
        1,
        "the presenter must be called exactly once"
    );
    prompts.remove(0)
}

#[test]
fn complete_modes_present_the_code_and_poll_to_success() {
    let _seams = begin();
    let presenter = presenter();
    let clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    install_device_provider(&sidecar, "mode");
    let schema = sidecar.dir().join("setup-schema.json");
    std::fs::write(&schema, SETUP_SCHEMA).expect("write the setup schema");
    sidecar.set_setup(Some(&schema), None);

    for (index, completion) in [
        SQL_DRIVER_PROMPT,
        SQL_DRIVER_COMPLETE,
        SQL_DRIVER_COMPLETE_REQUIRED,
    ]
    .into_iter()
    .enumerate()
    {
        if completion == SQL_DRIVER_PROMPT {
            // SQL_DRIVER_PROMPT always runs the driver's setup dialog.
            install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
                dsn: None,
                values: BTreeMap::new(),
            }]));
        }
        // Each completion mode starts with an empty token cache so it must
        // present the code and poll again.
        clear_token_cache();
        let text = device_code("mode");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, completion, &text),
            SQL_SUCCESS,
            "completion mode {completion}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let prompts = presenter.presented();
        assert_eq!(
            prompts.len(),
            index + 1,
            "completion mode {completion} must present the code once"
        );
        let prompt = &prompts[index];
        assert!(!prompt.user_code.expose().is_empty());
        assert!(!prompt.verification_uri.expose().is_empty());
        assert!(prompt.expires_in > Duration::ZERO);
        let _ = take_scripted_dialog();
        free_pair(env, dbc);
    }

    assert_eq!(
        requests_to(&transport, &device_url("mode")).len(),
        3,
        "each prompting connect issues one device authorization request"
    );
    assert!(
        clock.sleeps().len() >= 3,
        "each prompting connect waits at least one interval: {:?}",
        clock.sleeps()
    );
    drop(sidecar);
}

#[test]
fn noprompt_never_presents_a_code_and_fails_28000() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "noprompt";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &device_code(unique)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "28000",
        "noprompt without a cached token",
    );
    assert!(
        presenter.presented().is_empty(),
        "NOPROMPT must never display a device code"
    );
    assert!(
        transport.requests().is_empty(),
        "the consent check must run before the device authorization request"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sqlconnect_device_code_fails_28000_without_a_prompt() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "sqlconnect";
    install_device_provider(&sidecar, unique);

    // SQLConnect carries only DSN/UID/PWD; the sidecar requires OAuth2 and
    // supplies the device-flow provider.
    let values: BTreeMap<String, String> = [("Server".to_owned(), "db".to_owned())]
        .into_iter()
        .collect();
    OdbcIni::from_env()
        .write_dsn(Scope::User, "device-sqlconnect", "flex-odbc", &values)
        .expect("seed the device-code DSN");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(sql_connect(dbc, "device-sqlconnect"), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "28000",
        "sqlconnect device_code without consent",
    );
    assert!(
        presenter.presented().is_empty(),
        "SQLConnect must never display a device code"
    );
    assert!(
        transport.requests().is_empty(),
        "the consent check must run before the device authorization request"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn verification_uri_complete_is_opened_in_the_browser() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let browser = browser();
    let _transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "complete-uri";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let prompt = first_prompt(&presenter);
    let complete = prompt
        .verification_uri_complete
        .as_ref()
        .expect("the success response carries verification_uri_complete")
        .expose()
        .clone();
    let launched = browser.launched();
    assert_eq!(launched.len(), 1, "the complete URI must be opened once");
    assert_eq!(
        launched[0].url, complete,
        "the browser opens the complete URI"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn authorization_pending_then_success_completes_the_connect() {
    let _seams = begin();
    let presenter = presenter();
    let clock = clock();
    let _browser = browser();
    let transport = transport(
        DeviceAuthorizationMode::Success,
        TokenMode::DevicePendingThenSuccess,
    );
    let sidecar = fixture("auth-record");
    let unique = "pending";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(
        clock.sleeps(),
        vec![Duration::from_secs(5), Duration::from_secs(5)],
        "pending keeps the interval and polls again"
    );

    let authorization = requests_to(&transport, &device_url(unique));
    assert_eq!(authorization.len(), 1);
    assert_device_authorization_form(&authorization[0], unique);
    let polls = requests_to(&transport, &token_url(unique));
    assert_eq!(polls.len(), 2, "pending then success is two polls");
    for poll in &polls {
        assert_poll_form(poll, unique);
    }
    assert_eq!(count(&sidecar.reported(), "auth oauth2"), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn slow_down_increases_the_poll_interval_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let clock = clock();
    let _browser = browser();
    let transport = transport(
        DeviceAuthorizationMode::Success,
        TokenMode::DeviceSlowDownThenSuccess,
    );
    let sidecar = fixture("auth-record");
    let unique = "slow-down";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(
        clock.sleeps(),
        vec![
            Duration::from_secs(5),
            Duration::from_secs(10),
            Duration::from_secs(10),
        ],
        "slow_down adds five seconds and the interval stays increased"
    );
    assert_eq!(requests_to(&transport, &device_url(unique)).len(), 1);
    assert_eq!(requests_to(&transport, &token_url(unique)).len(), 3);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn device_code_expiry_is_28000_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::ExpiredToken);
    let sidecar = fixture("auth-record");
    let unique = "expired";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "expired_token");
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(
        requests_to(&transport, &token_url(unique)).len(),
        1,
        "expired_token is terminal"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn interactive_timeout_is_hy008_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let clock = clock();
    let _browser = browser();
    let transport = transport(
        DeviceAuthorizationMode::Success,
        TokenMode::DevicePendingThenSuccess,
    );
    let sidecar = fixture("auth-record");
    let unique = "interactive-timeout";
    install_device_provider(&sidecar, unique);
    // The consent bound falls between the first and second five-second poll
    // waits, so the pending poll past the bound must not be sent.
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "7000");
    let text = device_code(unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "interactive timeout");
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(
        requests_to(&transport, &token_url(unique)).len(),
        1,
        "the pending poll before the bound is allowed; no poll past it is"
    );
    assert!(
        clock.now() < Duration::from_secs(15),
        "the flow must not start a third poll interval: {:?}",
        clock.now()
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn access_denied_is_28000_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::AccessDenied);
    let sidecar = fixture("auth-record");
    let unique = "access-denied";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "access_denied");
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(requests_to(&transport, &token_url(unique)).len(), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn cached_device_token_connects_without_a_prompt() {
    let _seams = begin();
    let presenter = presenter();
    let clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "cached";
    install_device_provider(&sidecar, unique);
    let text = device_code(unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(presenter.presented().len(), 1);
    assert_eq!(requests_to(&transport, &device_url(unique)).len(), 1);
    assert_eq!(requests_to(&transport, &token_url(unique)).len(), 1);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "the cached device token must connect without consent: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        presenter.presented().len(),
        1,
        "a cached token must not present a code"
    );
    assert_eq!(
        requests_to(&transport, &device_url(unique)).len(),
        1,
        "a cached token must not issue a device authorization request"
    );
    assert_eq!(
        requests_to(&transport, &token_url(unique)).len(),
        1,
        "a cached token must not poll"
    );
    assert_eq!(clock.sleeps().len(), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn device_refresh_token_connects_silently() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "refresh";
    install_device_provider(&sidecar, unique);
    let text = format!(
        "OAuth2RefreshToken=seed-refresh-token;{}",
        device_code(unique)
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "a configured refresh token refreshes silently: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        presenter.presented().is_empty(),
        "the refresh grant must not present a code"
    );
    assert!(
        requests_to(&transport, &device_url(unique)).is_empty(),
        "the refresh grant must not issue a device authorization request"
    );
    let requests = requests_to(&transport, &token_url(unique));
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
    assert!(requests[0].has_field("refresh_token"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn device_flow_values_never_appear_in_the_mock_report_diagnostics_or_stderr() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(
        DeviceAuthorizationMode::Success,
        TokenMode::DeviceMalformedError,
    );
    let sidecar = fixture("auth-record");
    let unique = "redaction";
    install_device_provider(&sidecar, unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    // The malformed token response is HY000, so a diagnostic exists while the
    // device-flow values are still live in the prompt.
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &device_code(unique)),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "malformed device token");
    let prompt = first_prompt(&presenter);

    let user_code = prompt.user_code.expose().clone();
    let verification_uri = prompt.verification_uri.expose().clone();
    let complete = prompt
        .verification_uri_complete
        .as_ref()
        .expect("the success response carries verification_uri_complete")
        .expose()
        .clone();
    assert!(!user_code.is_empty());
    assert!(!verification_uri.is_empty());
    assert!(!complete.is_empty());

    let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
    let report = sidecar.reported();
    let requests = format!("{:?}", transport.requests());
    let prompt_debug = format!("{prompt:?}");
    for value in [&user_code, &verification_uri, &complete] {
        assert!(
            !diagnostic.contains(value),
            "diagnostic leaked {value:?}: {diagnostic}"
        );
        assert!(
            !report.contains(value),
            "mock report leaked {value:?}: {report}"
        );
        assert!(
            !requests.contains(value),
            "recorded request leaked {value:?}: {requests}"
        );
        assert!(
            !prompt_debug.contains(value),
            "prompt Debug leaked {value:?}: {prompt_debug}"
        );
    }

    // The device_code value is never stored; its name is the only record, and
    // the host's observables cannot print it.
    let polls = requests_to(&transport, &token_url(unique));
    assert_eq!(polls.len(), 1);
    assert!(polls[0].has_field("device_code"));
    assert_eq!(polls[0].field("device_code"), None);
    // The sidecar's captured stderr is bounded, so a chatty sidecar cannot
    // exhaust the test process. The success response's device_code never
    // reaches the sidecar, and the prompt values must stay off it too.
    let tail = sidecar.stderr_tail();
    assert!(
        tail.contains("grpc listening on"),
        "the stderr capture is live: {tail:?}"
    );
    for value in [
        "scripted-device-code",
        user_code.as_str(),
        verification_uri.as_str(),
        complete.as_str(),
    ] {
        assert!(
            !tail.contains(value),
            "sidecar stderr leaked {value:?}: {tail}"
        );
    }
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn non_https_device_authorization_endpoint_is_im001_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    let unique = "non-https";
    install_device_provider(&sidecar, unique);
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        "http://device-non-https.invalid/device",
    );
    let text = device_code(unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "non-https device authorization endpoint",
    );
    assert!(
        presenter.presented().is_empty(),
        "the configuration is rejected before any prompt"
    );
    assert!(
        transport.requests().is_empty(),
        "the configuration is rejected before any request"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_owned_device_code_keys_are_im001_end_to_end() {
    let _seams = begin();
    let presenter = presenter();
    let _clock = clock();
    let _browser = browser();
    let transport = transport(DeviceAuthorizationMode::Success, TokenMode::Success);
    let sidecar = fixture("auth-record");
    install_device_provider(&sidecar, "owned");

    for (key, value) in [
        ("OAuth2Flow", "device_code"),
        (
            "OAuth2DeviceAuthorizationEndpoint",
            "https://device-owned.invalid/device",
        ),
        ("OAuth2Preset", "device_code"),
        ("OAuth2DiscoveryUrl", "https://owned.invalid/device-config"),
    ] {
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let text = format!("DSN=mock;{key}={value}");
        assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR, "{key}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", key);
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        assert!(diagnostic.contains(key), "{key}: {diagnostic}");
        assert!(
            diagnostic.contains("sidecar owns OAuth2 provider configuration"),
            "{key}: {diagnostic}"
        );
        assert!(
            !diagnostic.contains(value),
            "{key}: the value must not be echoed: {diagnostic}"
        );
        free_pair(env, dbc);
    }

    assert!(
        presenter.presented().is_empty(),
        "the configuration is rejected before any prompt"
    );
    assert!(
        transport.requests().is_empty(),
        "the configuration is rejected before any request"
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
    drop(sidecar);
}
