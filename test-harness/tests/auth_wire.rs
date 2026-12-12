//! SDK conformance: static data-source authentication over the wire.
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes
//! (README "Mock sidecar auth modes"). There is no SQL Server capture; the
//! frozen contract in `docs/test-specs/phase-8/auth-wire.md` is the oracle.

use std::path::Path;
use std::time::Duration;

use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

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

fn connect_ansi(dbc: SQLHDBC, text: &str) -> (SQLRETURN, Vec<u8>) {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 256];
    let (return_code, length) = driver_connect(dbc, &mut input, &mut out);
    let length = usize::try_from(length).unwrap_or(0).min(out.len());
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
    // The connection string is still forwarded; the report redacts only its
    // secret value.
    assert!(
        report
            .lines()
            .any(|line| line.contains("UID=user") && line.contains("PWD=***")),
        "{report}"
    );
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
    let sidecar = config();
    sidecar.set_mode("auth-none");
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
    assert_eq!(count(&report, "request auth_config"), 0, "{report}");
    assert!(!report.contains("auth basic"), "{report}");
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
