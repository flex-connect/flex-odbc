// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: static data-source authentication over the wire.
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes
//! (README "Mock sidecar auth modes"). There is no SQL Server capture; the
//! frozen contract in `docs/test-specs/phase-8/auth-wire.md` is the oracle.

use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc::odbc::auth::{
    RecordedProxyPolicy, ScriptedBrowser, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter,
    ScriptedTransport, TokenMode, clear_token_cache, install_scripted_browser,
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    install_scripted_transport, take_scripted_browser, take_scripted_device_code_clock,
    take_scripted_device_code_presenter, take_scripted_transport,
};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

const OAUTH_CACHE_ROOT: &str = "FLEX_ODBC_OAUTH_CACHE_ROOT";

fn config() -> SidecarConfig {
    let sidecar = SidecarConfig::new(Path::new(MOCK));
    // The optional provider fields the sidecar may advertise alongside the
    // endpoint set. The mock reads them only in the auth modes that return an
    // OAuth2 provider.
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL",
        "https://discovery.flex-odbc.test/oidc-config",
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        "https://device.flex-odbc.test/device",
    );
    sidecar
}

/// A sidecar with no OAuth2 provider environment, so the mock returns an
/// absent `OAuth2Provider` message.
fn plain_config() -> SidecarConfig {
    SidecarConfig::new(Path::new(MOCK))
}

/// A complete sidecar provider for the given flow.
fn install_provider(sidecar: &SidecarConfig, suffix: &str, flow: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", flow);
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
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{suffix}"));
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{suffix}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        &format!("https://device-{suffix}.invalid/device"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
}

/// Clears the process-global seams and points the protected store at a
/// throwaway directory before and after a test.
struct Seams {
    cache_root: Option<tempfile::TempDir>,
    prior_cache_root: Option<std::ffi::OsString>,
}

impl Drop for Seams {
    fn drop(&mut self) {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        clear_token_cache();
        let _dir = self.cache_root.take();
        // Restore the runner-assigned root instead of leaking its removal.
        // SAFETY: the suite runs with `--test-threads=1`.
        unsafe {
            match self.prior_cache_root.take() {
                Some(value) => std::env::set_var(OAUTH_CACHE_ROOT, value),
                None => std::env::remove_var(OAUTH_CACHE_ROOT),
            }
        }
    }
}

fn begin() -> Seams {
    let _ = take_scripted_transport();
    let _ = take_scripted_browser();
    let _ = take_scripted_device_code_presenter();
    let _ = take_scripted_device_code_clock();
    clear_token_cache();
    let prior_cache_root = std::env::var_os(OAUTH_CACHE_ROOT);
    let cache_root = tempfile::tempdir().expect("a throwaway cache root");
    // SAFETY: the suite runs with `--test-threads=1`.
    unsafe { std::env::set_var(OAUTH_CACHE_ROOT, cache_root.path()) };
    Seams {
        cache_root: Some(cache_root),
        prior_cache_root,
    }
}

fn connect_ansi(dbc: SQLHDBC, text: &str) -> (SQLRETURN, Vec<u8>) {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 256];
    let (return_code, length) = driver_connect(dbc, &mut input, &mut out);
    let length = usize::try_from(length).unwrap_or(0).min(out.len());
    (return_code, out[..length].to_vec())
}

/// `SQLDriverConnect` with `SQL_DRIVER_COMPLETE`, so the interactive
/// authorization-code flow may launch the browser.
fn connect_ansi_complete(dbc: SQLHDBC, text: &str) -> (SQLRETURN, Vec<u8>) {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 256];
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: input is NUL-terminated, out is writable for its length, and the
    // window handle is an opaque non-null value.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            1234 as SQLHWND,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_COMPLETE,
        )
    };
    let length = usize::try_from(out_len).unwrap_or(0).min(out.len());
    (return_code, out[..length].to_vec())
}

fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn free(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn count(report: &str, needle: &str) -> usize {
    report.lines().filter(|line| *line == needle).count()
}

#[test]
fn hello_capability_bits_are_read_from_the_sidecar() {
    // Neither bit: a bearer family cannot be sent.
    {
        let sidecar = config();
        sidecar.set_mode("auth-none");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;AccessToken=secret");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "auth-none bearer");
        assert_eq!(count(&sidecar.reported(), "request auth_config"), 0);
        free(env, dbc);
    }

    // Material bit alone: auth is sent, no auth_config.
    {
        let sidecar = config();
        sidecar.set_mode("auth-material-only");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;AccessToken=secret");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert_eq!(count(&report, "request auth_config"), 0, "{report}");
        assert!(report.lines().any(|line| line == "auth bearer"), "{report}");
        free(env, dbc);
    }

    // Config bit alone is ignored.
    {
        let sidecar = config();
        sidecar.set_mode("auth-config-only");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;AccessToken=secret");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "auth-config-only bearer");
        let report = sidecar.reported();
        assert_eq!(count(&report, "request auth_config"), 0, "{report}");
        free(env, dbc);
    }

    // Both bits: the full path runs.
    {
        let sidecar = config();
        sidecar.set_mode("auth-both");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert_eq!(count(&report, "request auth_config"), 1, "{report}");
        assert!(report.lines().any(|line| line == "auth basic"), "{report}");
        free(env, dbc);
    }
}

#[test]
fn auth_config_is_exchanged_once_before_connect() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 1, "{report}");
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    let auth_config = report
        .lines()
        .position(|line| line == "request auth_config")
        .expect("auth_config line");
    let connect = report
        .lines()
        .position(|line| line == "request connect")
        .expect("connect line");
    assert!(
        auth_config < connect,
        "auth_config must precede connect: {report}"
    );
    free(env, dbc);
}

#[test]
fn connect_carries_the_inferred_family_authoritatively() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=user;PWD=password");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    free(env, dbc);
}

#[test]
fn auth_material_suppresses_connection_string_credential_parsing() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=user;PWD=password");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    // The connection string keeps its non-secret keys; structured auth removes
    // PWD from the wire.
    assert!(
        report.lines().any(|line| line == "DSN=mock;UID=user;"),
        "{report}"
    );
    assert!(!report.contains("PWD="), "{report}");
    assert!(!report.contains("password"), "{report}");
    free(env, dbc);
}

#[test]
fn access_token_literal_is_sent_as_bearer_material() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;AccessToken=sentinel-bearer-token");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth bearer"), "{report}");
    assert!(!report.contains("sentinel-bearer-token"), "{report}");
    free(env, dbc);
}

#[test]
fn api_key_name_and_value_are_sent() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(
        dbc,
        "DSN=mock;ApiKey=sentinel-api-key;ApiKeyName=X-Tenant-Key",
    );
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth api_key X-Tenant-Key"),
        "{report}"
    );
    assert!(!report.contains("sentinel-api-key"), "{report}");
    free(env, dbc);
}

#[test]
fn api_key_without_a_name_uses_the_sidecar_default() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;ApiKey=sentinel-api-key");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report.lines().any(|line| line == "auth api_key X-Api-Key"),
        "{report}"
    );
    assert!(!report.contains("sentinel-api-key"), "{report}");
    free(env, dbc);
}

#[test]
fn removed_keys_are_rejected_before_connect() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;BearerToken=sentinel-bearer-token");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "removed BearerToken");
    assert!(!diagnostics(SQL_HANDLE_DBC, dbc).contains("sentinel-bearer-token"));
    let report = sidecar.reported();
    assert_eq!(count(&report, "request connect"), 0, "{report}");
    free(env, dbc);
}

#[test]
fn legacy_sidecar_without_bits_uses_the_connection_string() {
    // Historical name retained: structured authentication is mandatory, so a
    // Basic connect against a sidecar without `supports_auth_material` is
    // IM001 before `auth_config` or `connect`.
    let sidecar = config();
    sidecar.set_mode("auth-none");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=user;PWD=password");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "legacy Basic without the material bit",
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
    free(env, dbc);
}

#[test]
fn uid_only_and_anonymous_connect_without_the_material_bit() {
    for (text, expected) in [
        ("DSN=mock;UID=user", "DSN=mock;UID=user"),
        ("DSN=mock", "DSN=mock"),
    ] {
        let temp = tempfile::tempdir().expect("tempdir");
        let record = temp.path().join("connection-strings.txt");
        let sidecar = plain_config();
        sidecar.set_mode("auth-none");
        sidecar.set_env(
            "MOCK_SIDECAR_RECORD_CONNECTION_STRING",
            &record.display().to_string(),
        );
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, text);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{text}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert_eq!(count(&report, "request auth_config"), 0, "{text}: {report}");
        assert_eq!(count(&report, "request connect"), 1, "{text}: {report}");
        assert!(
            !report.lines().any(|line| line.starts_with("auth ")),
            "{text}: no structured material is sent: {report}"
        );
        let recorded = std::fs::read_to_string(&record).expect("record file");
        assert_eq!(
            recorded,
            format!("connection_string connect {expected}\n"),
            "{text}"
        );
        free(env, dbc);
    }
}

#[test]
fn unparseable_connection_string_is_redacted_and_sends_no_material() {
    let temp = tempfile::tempdir().expect("tempdir");
    let record = temp.path().join("connection-strings.txt");
    let sidecar = plain_config();
    sidecar.set_mode("auth-both");
    sidecar.set_env(
        "MOCK_SIDECAR_RECORD_CONNECTION_STRING",
        &record.display().to_string(),
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let input = "DSN=mock;bare segment;UID=user;\
        PWD=SENTINEL-unparseable-pwd;\
        ApiKey=SENTINEL-unparseable-api-key;\
        AccessToken=SENTINEL-unparseable-access-token";
    let (return_code, _) = connect_ansi(dbc, input);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 1, "{report}");
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert!(
        !report.lines().any(|line| line.starts_with("auth ")),
        "an unparseable string sends no auth material: {report}"
    );
    let recorded = std::fs::read_to_string(&record).expect("record file");
    for kind in ["auth_config", "connect"] {
        let prefix = format!("connection_string {kind} ");
        let line = recorded
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("no {kind} line: {recorded}"));
        for kept in ["DSN=mock", "bare segment", "UID=user"] {
            assert!(line.contains(kept), "{kind} missing {kept}: {line}");
        }
        for dropped in ["PWD", "ApiKey", "AccessToken", "SENTINEL-unparseable"] {
            assert!(!line.contains(dropped), "{kind} leaked {dropped}: {line}");
        }
    }
    free(env, dbc);
}

#[test]
fn inferred_structured_family_without_the_material_bit_is_im001() {
    let sidecar = config();
    sidecar.set_mode("auth-none");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;AccessToken=secret");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "no material bit");
    assert_eq!(count(&sidecar.reported(), "request connect"), 0);
    free(env, dbc);
}

#[test]
fn auth_config_success_false_posts_no_connect() {
    let sidecar = config();
    sidecar.set_mode("auth-config-fail");
    sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    sidecar.set_env("MOCK_SIDECAR_MESSAGE", "auth configuration rejected");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "auth_config failure");
    assert_eq!(count(&sidecar.reported(), "request connect"), 0);
    free(env, dbc);
}

#[test]
fn empty_methods_list_uses_host_inference() {
    let sidecar = config();
    sidecar.set_mode("auth-config-empty");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    free(env, dbc);
}

#[test]
fn explicit_family_is_not_switched_on_a_sidecar_mismatch() {
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "anonymous");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "basic");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "sidecar rejects Basic");
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    free(env, dbc);
}

#[test]
fn auth_config_expiry_is_hyt00() {
    let sidecar = config();
    sidecar.set_mode("auth-config-hang");
    let started = std::time::Instant::now();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    // The auth exchange the connect request carries runs under the DBC login
    // deadline.
    // SAFETY: the connection is live and integer attributes pass the value in
    // ValuePtr.
    assert_eq!(
        unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_LOGIN_TIMEOUT, 1 as SQLPOINTER, 0) },
        SQL_SUCCESS
    );
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYT00", "auth_config hang");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the exchange deadline must be bounded"
    );
    free(env, dbc);
}

#[test]
fn malformed_auth_config_reply_is_hy000() {
    let sidecar = config();
    sidecar.set_mode("auth-config-malformed");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "malformed auth_config");
    assert_eq!(count(&sidecar.reported(), "request connect"), 0);
    free(env, dbc);
}

#[test]
fn secrets_never_appear_in_the_mock_report_or_diagnostics() {
    const SENTINEL: &str = "sentinel-auth-secret-value";

    // A structured family without the material bit fails with IM001; the
    // diagnostic must not carry the literal token.
    {
        let sidecar = config();
        sidecar.set_mode("auth-none");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, &format!("DSN=mock;AccessToken={SENTINEL}"));
        assert_eq!(return_code, SQL_ERROR);
        let diags = diagnostics(SQL_HANDLE_DBC, dbc);
        assert!(!diags.contains(SENTINEL), "{diags}");
        assert!(!sidecar.reported().contains(SENTINEL));
        let tail = sidecar.stderr_tail();
        assert!(
            tail.contains("grpc listening on"),
            "the stderr capture is live: {tail:?}"
        );
        assert!(!tail.contains(SENTINEL), "{tail}");
        free(env, dbc);
    }

    // A successful structured connect must not leak the token into the report.
    {
        let sidecar = config();
        sidecar.set_mode("auth-both");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, &format!("DSN=mock;AccessToken={SENTINEL}"));
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert!(
            !sidecar.reported().contains(SENTINEL),
            "{}",
            sidecar.reported()
        );
        let tail = sidecar.stderr_tail();
        assert!(
            tail.contains("grpc listening on"),
            "the stderr capture is live: {tail:?}"
        );
        assert!(!tail.contains(SENTINEL), "{tail}");
        free(env, dbc);
    }
}

#[test]
fn out_connection_string_echoes_only_application_supplied_secrets() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // The application supplied both the password and the bearer token. The
    // echo is the application string byte for byte, so it carries them and
    // adds no sidecar- or engine-supplied secret.
    let input = "DSN=mock;UID=u;PWD=app-password;AccessToken=app-token";
    let (return_code, echoed) = connect_ansi(dbc, input);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let echoed = text(&echoed);
    assert!(echoed.contains("PWD=app-password"), "{echoed}");
    assert!(echoed.contains("AccessToken=app-token"), "{echoed}");
    assert_eq!(echoed, input);
    free(env, dbc);
}

#[test]
fn out_connection_string_redacts_application_supplied_oauth2_secrets() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // A pre-acquired access token short-circuits acquisition, so the echo is
    // exactly the application string with the three OAuth2 secrets redacted:
    // no acquired or sidecar-supplied secret can be added.
    let input = "DSN=mock;PWD=app-password;\
         OAuth2AccessToken=app-access-token;\
         OAuth2RefreshToken=app-refresh-token;\
         OAuth2ClientSecret=app-client-secret";
    let (return_code, echoed) = connect_ansi(dbc, input);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let echoed = text(&echoed);
    assert_eq!(
        echoed,
        "DSN=mock;PWD=app-password;\
         OAuth2AccessToken=***;\
         OAuth2RefreshToken=***;\
         OAuth2ClientSecret=***",
        "each supplied OAuth2 secret must be redacted, PWD kept, nothing added"
    );
    assert!(echoed.contains("PWD=app-password"), "{echoed}");
    for secret in ["app-access-token", "app-refresh-token", "app-client-secret"] {
        assert!(!echoed.contains(secret), "leaked {secret}: {echoed}");
    }
    free(env, dbc);
}

#[test]
fn savefile_omits_secret_values_from_the_echo() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // The API-key family is selected and accepted, so the connect succeeds and
    // the echo is the SAVEFILE form: the reserved secrets are removed rather
    // than redacted, and the non-secret keys (including SAVEFILE itself)
    // remain in order for the Driver Manager to write the file.
    let input = "DRIVER=flex-odbc;DSN=mock;UID=u;PWD=pwd-sentinel;\
         ApiKey=api-sentinel;AccessToken=bearer-sentinel;SAVEFILE=C:/saved.dsn;";
    let (return_code, echoed) = connect_ansi(dbc, input);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let echoed = text(&echoed);
    assert_eq!(
        echoed, "DRIVER=flex-odbc;DSN=mock;UID=u;SAVEFILE=C:/saved.dsn;",
        "the reserved secrets must be omitted, not replaced with stars"
    );
    for secret in ["pwd-sentinel", "api-sentinel", "bearer-sentinel"] {
        assert!(!echoed.contains(secret), "leaked {secret}: {echoed}");
    }
    free(env, dbc);
}

#[test]
fn auth_config_and_connect_carry_the_redacted_connection_string() {
    let temp = tempfile::tempdir().expect("tempdir");
    let record = temp.path().join("connection-strings.txt");
    let sidecar = plain_config();
    sidecar.set_mode("auth-both");
    sidecar.set_env(
        "MOCK_SIDECAR_RECORD_CONNECTION_STRING",
        &record.display().to_string(),
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);

    let input = r"DRIVER=flex-odbc;DSN=mock;UID=app;Database=app;CertificateFile=C:\temp\x.pfx;CertificatePassword=SENTINEL-certificate-password;OAuth2ClientSecret=SENTINEL-oauth2-client-secret;OAuth2RefreshToken=SENTINEL-oauth2-refresh-token;OAuth2AccessToken=SENTINEL-oauth2-access-token;PWD=SENTINEL-pwd;ApiKey=SENTINEL-api-key;AccessToken=SENTINEL-access-token";
    let (return_code, _) = connect_ansi(dbc, input);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let recorded = std::fs::read_to_string(&record).expect("record file");
    let lines: Vec<&str> = recorded.lines().collect();
    for kind in ["auth_config", "connect"] {
        let prefix = format!("connection_string {kind} ");
        let line = lines
            .iter()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("no {kind} line: {recorded}"));
        for kept in [
            "DRIVER=flex-odbc",
            "DSN=mock",
            "UID=app",
            "Database=app",
            r"CertificateFile=C:\temp\x.pfx",
        ] {
            assert!(line.contains(kept), "{kind} missing {kept}: {line}");
        }
        for secret in [
            "SENTINEL-certificate-password",
            "SENTINEL-oauth2-client-secret",
            "SENTINEL-oauth2-refresh-token",
            "SENTINEL-oauth2-access-token",
            "SENTINEL-pwd",
            "SENTINEL-api-key",
            "SENTINEL-access-token",
        ] {
            assert!(!line.contains(secret), "{kind} leaked {secret}: {line}");
        }
        for key in [
            "CertificatePassword",
            "OAuth2ClientSecret",
            "OAuth2RefreshToken",
            "OAuth2AccessToken",
            "PWD",
            "ApiKey",
            "AccessToken",
        ] {
            assert!(!line.contains(key), "{kind} kept the key {key}: {line}");
        }
    }
    free(env, dbc);
}

#[test]
fn sidecar_provider_config_is_authoritative() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new());
    let sidecar = plain_config();
    sidecar.set_mode("auth-both");
    install_provider(&sidecar, "authoritative", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "post");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "1234");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=sidecar-secret");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://token-authoritative.invalid/token");
    assert_eq!(requests[0].field("client_id"), Some("client-authoritative"));
    assert_eq!(requests[0].field("scope"), Some("scope-authoritative"));
    assert!(requests[0].has_field("client_secret"));
    assert!(!requests[0].has_basic_authorization);
    assert_eq!(requests[0].timeout, Duration::from_millis(1234));
    free(env, dbc);
}

#[test]
fn sidecar_owned_oauth2_keys_are_rejected_before_auth_config() {
    let _seams = begin();
    let sidecar = config();
    sidecar.set_mode("auth-both");
    for (key, value) in [
        ("OAuth2Preset", "client_credentials"),
        ("OAuth2Flow", "client_credentials"),
        ("OAuth2Scope", "explicit-scope"),
        ("OAuth2DiscoveryUrl", "https://explicit.invalid/oidc-config"),
        ("OAuth2HttpTimeoutMs", "1234"),
    ] {
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let text = format!("DSN=mock;OAuth2ClientSecret=secret;{key}={value}");
        let (return_code, _) = connect_ansi(dbc, &text);
        assert_eq!(return_code, SQL_ERROR, "{key}");
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        assert!(diagnostic.starts_with("IM001:"), "{key}: {diagnostic}");
        assert!(diagnostic.contains(key), "{key}: {diagnostic}");
        assert!(
            diagnostic.contains("sidecar owns OAuth2 provider configuration"),
            "{key}: {diagnostic}"
        );
        assert!(
            !diagnostic.contains(value),
            "{key}: the value must not be echoed: {diagnostic}"
        );
        free(env, dbc);
    }
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
}

#[test]
fn material_only_sidecar_oauth2_is_im001_end_to_end() {
    let _seams = begin();
    let sidecar = config();
    sidecar.set_mode("auth-material-only");
    for text in [
        "DSN=mock;OAuth2AccessToken=literal",
        "DSN=mock;OAuth2ClientSecret=secret",
    ] {
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, text);
        assert_eq!(return_code, SQL_ERROR, "{text}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "material-only OAuth2");
        free(env, dbc);
    }
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
}

#[test]
fn empty_methods_or_absent_provider_oauth2_is_im001_end_to_end() {
    let _seams = begin();

    // Empty methods list.
    {
        let sidecar = config();
        sidecar.set_mode("auth-config-empty");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2AccessToken=literal");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "empty methods");
        assert_eq!(count(&sidecar.reported(), "request connect"), 0);
        free(env, dbc);
    }

    // Provider-less reply.
    {
        let sidecar = plain_config();
        sidecar.set_mode("auth-both");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2AccessToken=literal");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "absent provider");
        assert_eq!(count(&sidecar.reported(), "request connect"), 0);
        free(env, dbc);
    }
}

#[test]
fn provider_validation_failures_are_im001_end_to_end() {
    type Configure = fn(&SidecarConfig);

    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new());

    // Provider value defects, validated fail-closed even with a literal token.
    let value_cases: [(&str, Configure); 10] = [
        ("unknown default_flow", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "not_a_flow");
        }),
        ("unknown client_auth", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "not_a_mode");
        }),
        ("default flow not in flows", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOWS", "client_credentials");
        }),
        ("unknown flows entry", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_FLOWS",
                "authorization_code,not_a_flow",
            );
        }),
        ("non-https token endpoint", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                "http://token.invalid/token",
            );
        }),
        ("non-https discovery_url", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL",
                "http://discovery.invalid/oidc-config",
            );
        }),
        ("invalid redirect_uri", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI", "myapp:/callback");
        }),
        ("reserved cross-name token_response_fields", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN",
                "refresh_token",
            );
        }),
        ("access_token mapped to id_token", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN",
                "id_token",
            );
        }),
        ("refresh_token mapped to id_token", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN",
                "id_token",
            );
        }),
    ];
    for (index, (name, configure)) in value_cases.into_iter().enumerate() {
        let sidecar = plain_config();
        sidecar.set_mode("auth-both");
        install_provider(
            &sidecar,
            &format!("validation-{index}"),
            "authorization_code",
        );
        configure(&sidecar);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2AccessToken=literal");
        assert_eq!(return_code, SQL_ERROR, "{name}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", name);
        free(env, dbc);
    }

    // Missing per-flow settings, without a literal token.
    let missing_cases: [(&str, Configure, &str); 5] = [
        (
            "client_credentials missing client id",
            |sidecar| {
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "");
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                    "https://token.invalid/token",
                );
            },
            "DSN=mock;OAuth2ClientSecret=secret",
        ),
        (
            "client_credentials missing secret",
            |sidecar| {
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client");
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                    "https://token.invalid/token",
                );
                sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
            },
            "DSN=mock;",
        ),
        (
            "authorization_code missing authorization endpoint",
            |sidecar| {
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "authorization_code");
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client");
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                    "https://token.invalid/token",
                );
            },
            "DSN=mock;OAuth2ClientSecret=secret",
        ),
        (
            "device_code missing device endpoint",
            |sidecar| {
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "device_code");
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client");
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                    "https://token.invalid/token",
                );
                sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
            },
            "DSN=mock;",
        ),
        (
            "device_code with client secret",
            |sidecar| {
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "device_code");
                sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client");
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
                    "https://device.invalid/device",
                );
                sidecar.set_env(
                    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                    "https://token.invalid/token",
                );
            },
            "DSN=mock;OAuth2ClientSecret=secret",
        ),
    ];
    for (index, (name, configure, text)) in missing_cases.into_iter().enumerate() {
        let sidecar = plain_config();
        sidecar.set_mode("auth-both");
        configure(&sidecar);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, text);
        assert_eq!(return_code, SQL_ERROR, "{name} ({index})");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", name);
        free(env, dbc);
    }

    assert!(
        transport.requests().is_empty(),
        "provider validation fails before any request: {:?}",
        transport.requests()
    );
}

#[test]
fn provider_values_take_effect_end_to_end() {
    let _seams = begin();

    // default_flow=client_credentials and client_auth=post.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "values-cc", "client_credentials");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "post");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=secret");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));
        assert!(requests[0].has_field("client_secret"));
        assert!(!requests[0].has_basic_authorization);
        free(env, dbc);
    }

    // default_flow=authorization_code with a fixed-port redirect_uri.
    {
        let browser = install_scripted_browser(ScriptedBrowser::new());
        let transport = install_scripted_transport(ScriptedTransport::new());
        let reserved = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let port = reserved.local_addr().expect("reserved address").port();
        drop(reserved);
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "values-authz", "authorization_code");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI", &redirect_uri);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi_complete(dbc, "DSN=mock;OAuth2ClientSecret=secret");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let records = browser.launched();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].redirect_uri, redirect_uri);
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("authorization_code"));
        assert_eq!(
            requests[0].field("redirect_uri"),
            Some(redirect_uri.as_str())
        );
        free(env, dbc);
    }

    // default_flow=device_code.
    {
        let _browser = install_scripted_browser(ScriptedBrowser::new());
        let transport = install_scripted_transport(ScriptedTransport::new());
        let presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
        let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "values-device", "device_code");
        sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi_complete(dbc, "DSN=mock;");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(presenter.presented().len(), 1);
        let requests = transport.token_requests();
        assert!(
            requests.iter().any(|request| request.field("grant_type")
                == Some("urn:ietf:params:oauth:grant-type:device_code")),
            "the device grant must run: {requests:?}"
        );
        free(env, dbc);
    }

    // http_timeout_ms bounds the token exchange.
    {
        let _transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "values-http-timeout", "client_credentials");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "200");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let started = Instant::now();
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=secret");
        let elapsed = started.elapsed();
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "http_timeout_ms bound");
        assert!(
            elapsed >= Duration::from_millis(150) && elapsed < Duration::from_secs(10),
            "the provider http_timeout_ms bounds the exchange, took {elapsed:?}"
        );
        free(env, dbc);
    }

    // interactive_timeout_ms bounds the consent wait.
    {
        let _browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "values-interactive-timeout", "authorization_code");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "200");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let started = Instant::now();
        let (return_code, _) = connect_ansi_complete(dbc, "DSN=mock;OAuth2ClientSecret=secret");
        let elapsed = started.elapsed();
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "interactive_timeout_ms bound");
        assert!(
            elapsed >= Duration::from_millis(150) && elapsed < Duration::from_secs(10),
            "the provider interactive_timeout_ms bounds the consent wait, took {elapsed:?}"
        );
        free(env, dbc);
    }
}

#[test]
fn provider_scope_and_issuer_are_carried_into_oauth2_auth() {
    let _seams = begin();
    let _browser = install_scripted_browser(ScriptedBrowser::new());
    let _transport = install_scripted_transport(ScriptedTransport::new());

    let sidecar = plain_config();
    sidecar.set_mode("auth-record");
    install_provider(&sidecar, "scope-issuer", "client_credentials");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=secret");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "oauth2 scope=scope-scope-issuer"),
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "oauth2 issuer=https://issuer-scope-issuer.invalid"),
        "{report}"
    );
    free(env, dbc);
}

#[test]
fn host_side_oauth2_keys_still_work_end_to_end() {
    let _seams = begin();
    let _browser = install_scripted_browser(ScriptedBrowser::new());

    // OAuth2ClientSecret selects OAuth2 and stays redacted.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "host-secret", "client_credentials");
        let sentinel = "HOST-SECRET-sentinel-9a1";
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) =
            connect_ansi(dbc, &format!("DSN=mock;OAuth2ClientSecret={sentinel}"));
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        assert_eq!(transport.token_requests().len(), 1);
        free(env, dbc);
    }

    // A literal access token connects without any network request.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "host-access", "client_credentials");
        let sentinel = "HOST-ACCESS-sentinel-9a2";
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, &format!("DSN=mock;OAuth2AccessToken={sentinel}"));
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        assert!(
            transport.requests().is_empty(),
            "a literal access token makes no request: {:?}",
            transport.requests()
        );
        free(env, dbc);
    }

    // A literal refresh token runs the refresh grant and stays redacted.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "host-refresh", "client_credentials");
        let sentinel = "HOST-REFRESH-sentinel-9a3";
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) =
            connect_ansi(dbc, &format!("DSN=mock;OAuth2RefreshToken={sentinel}"));
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
        free(env, dbc);
    }

    // OAuth2Proxy selects the explicit proxy policy.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "host-proxy", "client_credentials");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(
            dbc,
            "DSN=mock;OAuth2ClientSecret=secret;OAuth2Proxy=http://127.0.0.1:3128",
        );
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].policy.proxy,
            RecordedProxyPolicy::Explicit {
                host: "127.0.0.1".to_owned(),
                port: 3128,
            }
        );
        free(env, dbc);
    }

    // UID remains a host-side key and partitions the cache.
    {
        let transport = install_scripted_transport(ScriptedTransport::new());
        let sidecar = plain_config();
        sidecar.set_mode("auth-record");
        install_provider(&sidecar, "host-uid", "client_credentials");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=secret;UID=alice");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(transport.token_requests().len(), 1);
        free(env, dbc);
    }
}

#[test]
fn sidecar_discovery_url_wins_over_sidecar_issuer() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new());
    let sidecar = plain_config();
    sidecar.set_mode("auth-both");
    let discovery_url = "https://discovery-wins.invalid/oidc-config";
    // The scripted document's issuer is derived from the discovery URL; the
    // provider issuer matches it so the connect succeeds and the fetched URL
    // proves the discovery URL won over the issuer-derived well-known URL.
    let issuer = discovery_url;
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client-wins");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_ISSUER", issuer);
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL", discovery_url);
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", "scope-wins");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(dbc, "DSN=mock;OAuth2ClientSecret=wins-secret");
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.discovery_requests();
    assert_eq!(
        requests.len(),
        1,
        "one discovery GET expected: {requests:?}"
    );
    assert_eq!(
        requests[0].url, discovery_url,
        "the provider discovery URL must be fetched"
    );
    assert_ne!(
        requests[0].url,
        format!("{issuer}/.well-known/openid-configuration"),
        "the provider issuer must be ignored"
    );
    free(env, dbc);
}

#[test]
fn sidecar_owned_discovery_url_key_is_im001_end_to_end() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new());
    let sidecar = config();
    sidecar.set_mode("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let (return_code, _) = connect_ansi(
        dbc,
        "DSN=mock;OAuth2ClientSecret=secret;\
         OAuth2DiscoveryUrl=https://explicit.invalid/oidc-config",
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "sidecar-owned OAuth2DiscoveryUrl key",
    );
    assert!(
        transport.discovery_requests().is_empty(),
        "no discovery request is made: {:?}",
        transport.discovery_requests()
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
    free(env, dbc);
}

#[test]
fn malformed_reply_enum_is_hy000_end_to_end() {
    let _seams = begin();

    // Out-of-enum methods value.
    {
        let sidecar = config();
        sidecar.set_mode("auth-both");
        sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "not_a_method");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "out-of-enum methods");
        assert_eq!(count(&sidecar.reported(), "request connect"), 0);
        free(env, dbc);
    }

    // Out-of-enum required value.
    {
        let sidecar = config();
        sidecar.set_mode("auth-both");
        sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "not_a_method");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let (return_code, _) = connect_ansi(dbc, "DSN=mock;UID=u;PWD=p");
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "out-of-enum required");
        assert_eq!(count(&sidecar.reported(), "request connect"), 0);
        free(env, dbc);
    }
}
