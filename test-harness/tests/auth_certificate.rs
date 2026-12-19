//! SDK conformance: client-certificate data-source authentication over the
//! wire (ADR 0011).
//!
//! These tests drive the linked SDK against the mock sidecar's certificate
//! modes. There is no SQL Server capture; the frozen contract in
//! `docs/test-specs/phase-8/certificate-auth.md` is the oracle.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

const THUMBPRINT: &str = "0123456789abcdef0123456789abcdef01234567";
const CERTIFICATE_FILE: &str = r"C:\flex-test\client.pfx";
const KEY_FILE: &str = r"C:\flex-test\client.key";
const PASSWORD_SENTINEL: &str = "flex-test-certificate-password-sentinel";

fn config() -> SidecarConfig {
    SidecarConfig::new(Path::new(MOCK))
}

fn line_count(report: &str, needle: &str) -> usize {
    report.lines().filter(|line| *line == needle).count()
}

fn connect_noprompt(dbc: SQLHDBC, text: &str) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 512];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    return_code
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn store_connect() -> String {
    format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
}

fn file_connect() -> String {
    format!("DSN=mock;CertificateFile={CERTIFICATE_FILE}")
}

#[test]
fn hello_advertises_the_certificate_bit_in_each_certificate_auth_mode() {
    // Every mode that advertises material support also advertises the
    // certificate capability, so a certificate connect reaches the sidecar.
    for mode in ["auth-material-only", "auth-both", "auth-record"] {
        let sidecar = config();
        sidecar.set_mode(mode);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect_noprompt(dbc, &store_connect()),
            SQL_SUCCESS,
            "mode {mode}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert!(
            report
                .lines()
                .any(|line| line == "auth certificate source=store"),
            "mode {mode}: {report}"
        );
        free_pair(env, dbc);
    }
}

#[test]
fn certificate_bit_is_ignored_without_the_material_bit() {
    // The certificate bit alone changes nothing: with material support cleared
    // the host sends no CertificateAuth and an inferred certificate family is
    // IM001.
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect_noprompt(dbc, &store_connect()), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "certificate bit without material",
    );
    let report = sidecar.reported();
    assert!(
        !report.lines().any(|line| line == "request connect"),
        "no connect may be sent: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn certificate_store_connect_records_source_and_store() {
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &store_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate source=store"),
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate store=current_user"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn certificate_file_connect_records_source_and_presence_booleans() {
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "DSN=mock;CertificateFile={CERTIFICATE_FILE};CertificateKeyFile={KEY_FILE};CertificatePassword={PASSWORD_SENTINEL}"
    );
    assert_eq!(
        connect_noprompt(dbc, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate source=file"),
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate key_file=present"),
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate password=present"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn certificate_report_never_records_a_path_thumbprint_or_password() {
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "DSN=mock;CertificateFile={CERTIFICATE_FILE};CertificateKeyFile={KEY_FILE};CertificatePassword={PASSWORD_SENTINEL}"
    );
    assert_eq!(
        connect_noprompt(dbc, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    // The certificate lines carry only the source kind and presence booleans;
    // the forwarded-string line carries the non-secret path and key file
    // unchanged (ADR 0011 §9), and never the password.
    for line in report
        .lines()
        .filter(|line| line.starts_with("auth certificate "))
    {
        for value in [CERTIFICATE_FILE, KEY_FILE, THUMBPRINT] {
            assert!(
                !line.contains(value),
                "a certificate report line carries {value}: {line}"
            );
        }
    }
    assert!(
        !report.contains(PASSWORD_SENTINEL),
        "the report leaked the password: {report}"
    );
    assert!(
        !sidecar.stderr_tail().contains(PASSWORD_SENTINEL),
        "stderr leaked the password"
    );
    assert!(
        !diagnostics(SQL_HANDLE_DBC, dbc).contains(PASSWORD_SENTINEL),
        "diagnostics leaked the password"
    );
    free_pair(env, dbc);

    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &store_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    for line in report
        .lines()
        .filter(|line| line.starts_with("auth certificate "))
    {
        assert!(
            !line.contains(THUMBPRINT),
            "a certificate report line carries the thumbprint: {line}"
        );
    }
    assert!(!sidecar.stderr_tail().contains(THUMBPRINT));
    free_pair(env, dbc);
}

#[test]
fn mock_owns_the_certificate_identity_fixture() {
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &store_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(
        line_count(
            &report,
            "certificate identity flex-test-certificate-identity"
        ),
        1,
        "{report}"
    );
    for line in report
        .lines()
        .filter(|line| line.contains("flex-test-certificate-identity"))
    {
        assert!(
            line.starts_with("certificate identity "),
            "the host request carried the fixture identity: {line}"
        );
    }
    free_pair(env, dbc);
}

fn expect_certificate_outcome(outcome: &str, selector: &str, state: &str) {
    let sidecar = config();
    sidecar.set_mode("auth-record");
    sidecar.set_env("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", outcome);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, selector),
        SQL_ERROR,
        "outcome {outcome}"
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, state, outcome);
    free_pair(env, dbc);
}

#[test]
fn store_missing_is_im001() {
    expect_certificate_outcome("store_missing", &store_connect(), "IM001");
}

#[test]
fn store_ambiguous_is_im001() {
    expect_certificate_outcome("store_ambiguous", &store_connect(), "IM001");
}

#[test]
fn store_no_key_is_im001() {
    expect_certificate_outcome("store_no_key", &store_connect(), "IM001");
}

#[test]
fn file_unreadable_is_im001() {
    expect_certificate_outcome("file_unreadable", &file_connect(), "IM001");
}

#[test]
fn file_malformed_is_im001() {
    expect_certificate_outcome("file_malformed", &file_connect(), "IM001");
}

#[test]
fn file_missing_key_is_im001() {
    expect_certificate_outcome("file_missing_key", &file_connect(), "IM001");
}

#[test]
fn file_key_mismatch_is_im001() {
    expect_certificate_outcome("file_key_mismatch", &file_connect(), "IM001");
}

#[test]
fn file_bad_password_is_im001() {
    expect_certificate_outcome("file_bad_password", &file_connect(), "IM001");
}

#[test]
fn file_insecure_dacl_is_im001() {
    expect_certificate_outcome("file_insecure_dacl", &file_connect(), "IM001");
}

#[test]
fn malformed_certificate_wire_is_hy000() {
    expect_certificate_outcome("malformed", &store_connect(), "HY000");
}

#[test]
fn reject_family_certificate_is_28000() {
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "certificate");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect_noprompt(dbc, &store_connect()), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "reject certificate");
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate source=store"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn handshake_08001_is_08001() {
    expect_certificate_outcome("handshake_08001", &store_connect(), "08001");
}

#[test]
fn required_certificate_from_auth_config_with_a_selector_sends_it() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "certificate");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "certificate");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &store_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate source=store"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn required_certificate_without_a_selector_is_im001() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "certificate");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "certificate");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect_noprompt(dbc, "DSN=mock"), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "required certificate");
    let report = sidecar.reported();
    assert!(
        !report.lines().any(|line| line == "request connect"),
        "no connect may be sent: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn explicit_basic_with_required_certificate_is_28000_without_a_switch() {
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "certificate");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "certificate");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "basic");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect_noprompt(dbc, "DSN=mock;UID=u;PWD=p"), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "explicit basic");
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    assert!(
        !report
            .lines()
            .any(|line| line.starts_with("auth certificate")),
        "the host switched families: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn empty_methods_list_uses_host_certificate_inference() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &store_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth certificate source=store"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn connection_string_forwarding_omits_pwd() {
    // A certificate string with no secret reaches the sidecar verbatim.
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let text = format!("DSN=mock;CertificateThumbprint={THUMBPRINT};Encrypt=yes");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(line_count(&report, &text), 1, "{report}");
    free_pair(env, dbc);

    // Structured certificate auth removes an ignored PWD from the wire, and the
    // mock never logs its value (ADR 0011 §9).
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let ignored_pwd = "ignored-pwd-sentinel-7f3a";
    let text = format!("DSN=mock;CertificateThumbprint={THUMBPRINT};PWD={ignored_pwd};Encrypt=yes");
    let expected = format!("DSN=mock;CertificateThumbprint={THUMBPRINT};Encrypt=yes");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(line_count(&report, &expected), 1, "{report}");
    assert!(!report.contains("PWD="), "{report}");
    assert!(
        !report.contains(ignored_pwd),
        "the report leaked PWD: {report}"
    );
    assert!(!sidecar.stderr_tail().contains(ignored_pwd));
    free_pair(env, dbc);
}

#[test]
fn certificate_gate_is_hermetic() {
    // The mock scripts every outcome: no real store, file, TLS handshake, or
    // network is opened, and no synthetic fixture reaches the host request.
    let sidecar = config();
    sidecar.set_mode("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, &file_connect()),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(
        line_count(
            &report,
            "certificate identity flex-test-certificate-identity"
        ),
        1,
        "{report}"
    );
    assert!(
        !sidecar.stderr_tail().contains(CERTIFICATE_FILE),
        "no real certificate file is read"
    );
    free_pair(env, dbc);
}
