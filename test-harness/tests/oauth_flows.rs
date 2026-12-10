//! SDK conformance: OAuth2 connect wiring and SQLSTATE mapping.
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes and
//! the scripted OIDC transport and browser seams. There is no SQL Server
//! capture; the frozen contract in `docs/test-specs/phase-8/oauth-flows.md` is
//! the oracle. Every test mutates process globals (the seams, `MOCK_SIDECAR_*`,
//! the token cache), so the suite runs single-threaded.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flex_odbc::odbc::auth::{
    DiscoveryMode, ScriptedBrowser, ScriptedDiscoveryClock, ScriptedTransport, TokenMode,
    install_scripted_browser, install_scripted_discovery_clock, install_scripted_transport,
    take_scripted_browser, take_scripted_discovery_clock, take_scripted_transport,
};
use flex_odbc::setup::engine::take_scripted_dialog;
use flex_odbc::setup::engine::{DialogOutcome, ScriptedDialog, install_scripted_dialog};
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
        let _ = take_scripted_dialog();
        let _ = take_scripted_discovery_clock();
    }
}

fn begin() -> Seams {
    let _ = take_scripted_transport();
    let _ = take_scripted_browser();
    let _ = take_scripted_dialog();
    let _ = take_scripted_discovery_clock();
    Seams
}

fn browser() -> Arc<ScriptedBrowser> {
    install_scripted_browser(ScriptedBrowser::new())
}

fn transport() -> Arc<ScriptedTransport> {
    install_scripted_transport(ScriptedTransport::new())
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

/// An explicit client-credentials configuration with a unique cache partition.
fn client_credentials(unique: &str) -> String {
    format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=client-{unique};\
         OAuth2ClientSecret=client-secret-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// An explicit authorization-code configuration with unique endpoints.
fn authorization_code(unique: &str) -> String {
    format!(
        "OAuth2ClientId=client-{unique};\
         OAuth2AuthorizationEndpoint=https://authorize-{unique}.invalid/authorize;\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000;\
         OAuth2InteractiveTimeoutMs=2000"
    )
}

/// A client-credentials configuration whose endpoints come from discovery:
/// a unique issuer and no explicit token endpoint.
fn discovered(unique: &str) -> String {
    format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=discovered-{unique};\
         OAuth2ClientSecret=discovered-secret-{unique};\
         OAuth2Issuer=https://issuer-{unique}.invalid;\
         OAuth2HttpTimeoutMs=2000"
    )
}

fn install_provider(sidecar: &SidecarConfig, suffix: &str) {
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_ISSUER",
        &format!("https://issuer-{suffix}.invalid"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
        &format!("https://authorize-{suffix}.invalid/authorize"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{suffix}.invalid/token"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_SCOPE",
        &format!("sidecar-scope-{suffix}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("sidecar-client-{suffix}"),
    );
}

#[test]
fn noprompt_and_sqlconnect_never_launch_the_browser() {
    let _seams = begin();
    let browser = browser();
    let _transport = transport();

    // NOPROMPT with explicit authorization-code configuration.
    {
        let sidecar = fixture("auth-both");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &authorization_code("a-noprompt")),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "noprompt without a token");
        free_pair(env, dbc);
        drop(sidecar);
    }

    // SQLConnect never prompts either; the sidecar requires OAuth2 and the
    // host must refuse the interactive flow.
    {
        let sidecar = fixture("auth-both");
        sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
        install_provider(&sidecar, "sqlconnect");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(sql_connect(dbc, "mock"), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "sqlconnect without a token");
        free_pair(env, dbc);
        drop(sidecar);
    }

    assert!(
        browser.launched().is_empty(),
        "a browser was launched: {:?}",
        browser.launched()
    );
}

#[test]
fn complete_modes_launch_the_browser_once() {
    let _seams = begin();

    let sidecar = fixture("auth-both");
    let schema = sidecar.dir().join("setup-schema.json");
    std::fs::write(&schema, SETUP_SCHEMA).expect("write the setup schema");
    sidecar.set_setup(Some(&schema), None);

    for completion in [
        SQL_DRIVER_PROMPT,
        SQL_DRIVER_COMPLETE,
        SQL_DRIVER_COMPLETE_REQUIRED,
    ] {
        let browser = browser();
        let _transport = transport();
        install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
            dsn: None,
            values: BTreeMap::new(),
        }]));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let text = authorization_code(&format!("mode-{completion}"));
        assert_eq!(
            connect(dbc, completion, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(
            browser.launched().len(),
            1,
            "completion mode {completion} must launch the browser once"
        );
        let _ = take_scripted_dialog();
        free_pair(env, dbc);
    }
    drop(sidecar);
}

#[test]
fn noprompt_with_a_cached_unexpired_token_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = client_credentials("a-cached");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        1,
        "the second connect must reuse the cached token"
    );
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_a_silent_refresh_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = "OAuth2RefreshToken=seed-refresh-token;\
         OAuth2ClientId=refresh-client;\
         OAuth2TokenEndpoint=https://refresh.invalid/token;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
    assert!(requests[0].has_field("refresh_token"));
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_client_credentials_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-cc")),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));
    assert_eq!(requests[0].field("client_id"), Some("client-a-cc"));
    assert_eq!(requests[0].field("scope"), Some("scope-a-cc"));
    assert!(requests[0].has_basic_authorization);
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_a_pre_acquired_token_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=pre-acquired"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        transport.requests().is_empty(),
        "a pre-acquired token must not contact the network"
    );
    assert!(browser.launched().is_empty());
    assert_eq!(count(&sidecar.reported(), "auth oauth2"), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_required_oauth2_selects_oauth2_with_provider_metadata() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    install_provider(&sidecar, "required");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    // No application family key: the sidecar's provider drives the flow.
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, "Server=provider"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(browser.launched().len(), 1);
    let authorization_url = &browser.launched()[0].url;
    assert!(
        authorization_url.contains("scope=sidecar-scope-required"),
        "{authorization_url}"
    );
    assert!(
        authorization_url.contains("client_id=sidecar-client-required"),
        "{authorization_url}"
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url, "https://token-required.invalid/token",
        "the sidecar token endpoint must be used"
    );
    assert_eq!(
        requests[0].field("client_id"),
        Some("sidecar-client-required")
    );
    assert_eq!(count(&sidecar.reported(), "auth oauth2"), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn explicit_oauth2_keys_win_over_sidecar_provider_defaults() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "defaults");

    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=explicit-client;\
         OAuth2ClientSecret=explicit-secret;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2Scope=explicit-scope;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://explicit.invalid/token");
    assert_eq!(requests[0].field("client_id"), Some("explicit-client"));
    assert_eq!(requests[0].field("scope"), Some("explicit-scope"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_fills_only_absent_client_id_scope_and_endpoints() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "fills");

    // The explicit token endpoint and secret win; the sidecar supplies only the
    // absent client id and scope.
    let text = "OAuth2Preset=client_credentials;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2ClientSecret=explicit-secret;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://explicit.invalid/token");
    assert_eq!(requests[0].field("client_id"), Some("sidecar-client-fills"));
    assert_eq!(requests[0].field("scope"), Some("sidecar-scope-fills"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn client_secret_refresh_token_and_code_verifier_never_come_from_the_sidecar() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "nosecret");

    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=explicit-client;\
         OAuth2ClientSecret=explicit-client-secret;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    // The provider carries no secret, refresh token, or verifier field, and the
    // request carries none the application did not supply.
    assert!(!requests[0].has_field("refresh_token"));
    assert!(!requests[0].has_field("code_verifier"));
    assert_eq!(requests[0].field("client_id"), Some("explicit-client"));
    assert!(requests[0].has_basic_authorization);

    let report = sidecar.reported();
    assert!(!report.contains("explicit-client-secret"), "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn explicit_oauth2_family_not_accepted_by_the_sidecar_is_28000() {
    let _seams = begin();
    let sidecar = fixture("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=rejected-token"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "explicit oauth2 rejected");
    let report = sidecar.reported();
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn connect_sends_one_access_token_and_no_refresh_or_client_secret() {
    let _seams = begin();
    let sidecar = fixture("auth-record");
    let text = "OAuth2AccessToken=only-access-token;\
         OAuth2RefreshToken=unused-refresh-token;\
         OAuth2ClientSecret=unused-client-secret";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    assert_eq!(
        report
            .lines()
            .filter(|line| line.starts_with("auth "))
            .count(),
        1,
        "exactly one auth material must be sent: {report}"
    );
    assert!(!report.contains("only-access-token"), "{report}");
    assert!(!report.contains("unused-refresh-token"), "{report}");
    assert!(!report.contains("unused-client-secret"), "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn token_rejected_after_connect_is_28000_on_that_call() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000");
    let text = client_credentials("a-late");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(transport.token_requests().len(), 1);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut query = b"SELECT 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(&mut query), SQL_NTS_LEN as SQLINTEGER),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "late token rejection");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // The rejected token was evicted, so a new connect acquires a fresh one.
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        2,
        "the new connect must refresh the rejected token"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn interactive_consent_callback_completes_the_connect() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(
            dbc,
            SQL_DRIVER_COMPLETE,
            &authorization_code("a-interactive")
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(browser.launched().len(), 1);
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("authorization_code"));
    assert!(requests[0].has_field("code"));
    assert!(requests[0].has_field("code_verifier"));
    let redirect = requests[0].field("redirect_uri").expect("redirect uri");
    assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
    assert!(redirect.ends_with("/callback"), "{redirect}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn interactive_timeout_is_hy008_end_to_end() {
    let _seams = begin();
    let browser = install_scripted_browser(ScriptedBrowser::silent());
    let _transport = transport();
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = authorization_code("a-timeout").replace(
        "OAuth2InteractiveTimeoutMs=2000",
        "OAuth2InteractiveTimeoutMs=200",
    );
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "interactive timeout");
    assert_eq!(browser.launched().len(), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn access_denied_is_28000_end_to_end() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::AccessDenied));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &authorization_code("a-denied")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "access_denied");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn non_bearer_token_type_is_hy000_end_to_end() {
    let _seams = begin();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::NonBearerType));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-nonbearer")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "non-Bearer token type");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn malformed_token_response_reports_hy000_via_diag_rec() {
    let _seams = begin();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::MalformedToken));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-malformed")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "malformed token");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn oauth2_secrets_never_appear_in_reports_or_diagnostics() {
    let _seams = begin();
    let sidecar = fixture("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");
    let sentinel = "SENTINEL-oauth2-secret-7f3a";
    let text = format!("OAuth2AccessToken={sentinel};OAuth2ClientSecret={sentinel}-client");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "rejected sentinel token");
    let diagnostics_text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(!diagnostics_text.contains(sentinel), "{diagnostics_text}");
    let report = sidecar.reported();
    assert!(!report.contains(sentinel), "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn discovery_ttl_is_enforced_end_to_end() {
    let _seams = begin();
    let clock = install_scripted_discovery_clock(ScriptedDiscoveryClock::new());
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = discovered("ttl");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.discovery_requests().len(),
        1,
        "two connects within the TTL must share one discovery GET"
    );

    clock.advance(Duration::from_secs(300));
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.discovery_requests().len(),
        2,
        "the stale entry must be re-fetched exactly once"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn expired_discovery_refetch_failure_is_08001_end_to_end() {
    let _seams = begin();
    let clock = install_scripted_discovery_clock(ScriptedDiscoveryClock::new());
    let transport = install_scripted_transport(
        ScriptedTransport::new().discovery(DiscoveryMode::SuccessThenNetworkFailure),
    );
    let sidecar = fixture("auth-record");
    let text = discovered("expired");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    clock.advance(Duration::from_secs(301));
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "expired discovery refetch");
    assert_eq!(
        transport.discovery_requests().len(),
        2,
        "the first GET succeeds and the expiry re-fetch is the second"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn token_transport_failure_refetches_discovery_but_surfaces_08001() {
    let _seams = begin();
    let first = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Timeout));
    let sidecar = fixture("auth-record");
    let text = discovered("token-failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "token transport failure");
    assert_eq!(
        first.discovery_requests().len(),
        2,
        "the token 08001 must trigger exactly one metadata re-fetch"
    );
    assert_eq!(
        first.token_requests().len(),
        1,
        "the token request must not be retried"
    );

    // The refreshed metadata is fresh and reused: a later connect issues no
    // discovery GET and completes against a succeeding token endpoint.
    let refreshed = transport();
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        refreshed.discovery_requests().is_empty(),
        "the refreshed metadata must be reused: {:?}",
        refreshed.discovery_requests()
    );
    free_pair(env, dbc);
    drop(sidecar);
}

// --- Mid-session refresh (Phase 8, ADR 0009 decision 6) --------------------

const WAIT: Duration = Duration::from_secs(2);

/// A client configuration with a refresh token but no pre-acquired access
/// token, so `connect` runs the `refresh_token` grant.
fn refresh_connection(unique: &str) -> String {
    format!(
        "OAuth2RefreshToken=seed-refresh-{unique};\
         OAuth2ClientId=refresh-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// A pre-acquired access token plus a refresh token for the mid-session path.
fn access_and_refresh_connection(unique: &str, access: &str, refresh: &str) -> String {
    format!(
        "OAuth2AccessToken={access};\
         OAuth2RefreshToken={refresh};\
         OAuth2ClientId=refresh-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

fn statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    stmt
}

fn exec(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = b"SELECT 1\0".to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER)
}

fn set_query_timeout(stmt: SQLHSTMT, seconds: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and an integer attribute passes the
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, seconds as SQLPOINTER, 0) }
}

/// Wait (bounded) until the mock's report contains `line`.
fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if config.reported().lines().any(|entry| entry == line) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "the mock never reported {line:?}; report:\n{}",
        config.reported()
    );
}

fn wait_exited(pid: u32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if process_exited(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the sidecar did not exit");
}

#[test]
fn rejected_token_refreshes_and_retries_once_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh");
    let text = refresh_connection("refresh-retry");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        1,
        "the connect token grant"
    );

    let stmt = statement(dbc);
    assert_eq!(
        exec(stmt),
        SQL_SUCCESS,
        "a refreshed retry succeeds: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let requests = transport.token_requests();
    assert_eq!(requests.len(), 2, "one mid-session refresh acquisition");
    assert_eq!(requests[1].field("grant_type"), Some("refresh_token"));
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 2, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");
    assert_eq!(count(&report, "refresh_auth replaced"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_without_the_capability_sees_todays_behavior() {
    let _seams = begin();
    let sidecar = fixture("auth-reject-no-refresh");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(
            dbc,
            SQL_DRIVER_NOPROMPT,
            "OAuth2AccessToken=no-refresh-gate"
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "no refresh capability");

    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(
        count(&report, "request refresh_auth"),
        0,
        "a sidecar without the bit must never receive the frame: {report}"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn second_rejection_is_not_retried() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_COUNT", "2");
    let text = refresh_connection("refresh-twice");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "second rejection");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request exec_direct"),
        2,
        "exactly one retry: {report}"
    );
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_rejection_is_28000() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-reject");
    let text = refresh_connection("refresh-reject");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "refresh rejected");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");
    assert_eq!(count(&report, "refresh_auth replaced"), 0, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn malformed_refresh_reply_is_hy000() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-malformed");
    let text = refresh_connection("refresh-malformed");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "malformed refresh reply");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_hang_is_08s01_and_reaps_the_sidecar() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-hang");
    let text = refresh_connection("refresh-hang");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let pid = sidecar.read_pid();
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(
        set_query_timeout(stmt, 1),
        SQL_SUCCESS,
        "a one-second query deadline"
    );
    let started = Instant::now();
    assert_eq!(exec(stmt), SQL_ERROR);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the refresh deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "08S01", "refresh hang");

    assert_eq!(transport.token_requests().len(), 2);
    wait_exited(pid);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_token_is_never_in_the_mock_report_or_diagnostics() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-reject");
    let access = "SENTINEL-access-5c1d";
    let refresh = "SENTINEL-refresh-9a42";
    let text = access_and_refresh_connection("refresh-sentinel", access, refresh);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "redacted refresh");

    assert_eq!(
        transport.token_requests().len(),
        1,
        "one mid-session refresh acquisition"
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request refresh_auth"),
        1,
        "the mid-session frame was sent: {report}"
    );
    assert!(!report.contains(access), "{report}");
    assert!(!report.contains(refresh), "{report}");
    let statement_diagnostics = diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        !statement_diagnostics.contains(access),
        "{statement_diagnostics}"
    );
    assert!(
        !statement_diagnostics.contains(refresh),
        "{statement_diagnostics}"
    );
    let connection_diagnostics = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        !connection_diagnostics.contains(access),
        "{connection_diagnostics}"
    );
    assert!(
        !connection_diagnostics.contains(refresh),
        "{connection_diagnostics}"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn cancel_during_refresh_is_hy008() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-refresh-cancel");
    let text = refresh_connection("refresh-cancel");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let stmt = stmt_token as SQLHSTMT;
        exec(stmt)
    });
    wait_for_report(&sidecar, "request refresh_auth");
    assert_eq!(
        cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the connection cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the exec_direct thread finishes"),
        SQL_ERROR,
        "the canceled operation fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancel during refresh");

    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request exec_direct"),
        1,
        "a canceled operation is never retried: {report}"
    );
    assert_eq!(count(&report, "refresh_auth replaced"), 0, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_closed_connection_is_08003() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-closed");
    let text = refresh_connection("refresh-closed");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "08003", "closed refresh target");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}
