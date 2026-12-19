//! SDK conformance: Windows integrated data-source authentication over the
//! wire (ADR 0011).
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes.
//! There is no SQL Server capture; the frozen contract in
//! `docs/test-specs/phase-8/integrated-auth.md` is the oracle.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::Path;

use flex_odbc::setup_engine::engine::{
    DialogOutcome, ScriptedDialog, install_scripted_dialog, take_scripted_dialog,
};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

/// A setup schema with no required property, so `COMPLETE` modes need no
/// dialog and `PROMPT` can be scripted.
const SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string"}
    ]
  }]
}"#;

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

fn connect_completion(
    dbc: SQLHDBC,
    text: &str,
    completion: SQLUSMALLINT,
    window: SQLHWND,
) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 512];
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: the input is NUL-terminated, the output is writable, and the
    // handle is live.
    unsafe {
        SQLDriverConnect(
            dbc,
            window,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            completion,
        )
    }
}

fn window(handle: usize) -> SQLHWND {
    handle as SQLHWND
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn submit(values: &[(&str, &str)]) -> DialogOutcome {
    DialogOutcome::Submit {
        dsn: None,
        values: values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn install_dialog() {
    install_scripted_dialog(ScriptedDialog::new([submit(&[("Server", "dialog")])]));
}

/// Drop an unconsumed scripted dialog so it cannot leak into another test.
fn clear_dialog() {
    let _ = take_scripted_dialog();
}

#[test]
fn hello_advertises_the_integrated_bit_in_each_auth_mode() {
    // Every mode that advertises material support also advertises the
    // integrated capability, so an integrated connect reaches the sidecar.
    for mode in ["auth-material-only", "auth-both", "auth-record"] {
        let sidecar = config();
        sidecar.set_mode(mode);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let return_code = connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "mode {mode}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert!(
            report
                .lines()
                .any(|line| line == "auth integrated allow_ui=false"),
            "mode {mode}: {report}"
        );
        free_pair(env, dbc);
    }

    // `auth-reject` advertises the bit too: the material is sent and the
    // sidecar rejects it, rather than the host refusing with IM001 first.
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "auth-reject integrated");
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false")
    );
    free_pair(env, dbc);
}

#[test]
fn withheld_integrated_bit_is_ignored_without_the_material_bit() {
    // Withholding the integrated bit changes only the integrated family; a
    // Basic connect still uses the advertised material capability.
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT", "1");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;UID=u;PWD=p"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(report.lines().any(|line| line == "auth basic"), "{report}");
    free_pair(env, dbc);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "withheld integrated bit");
    free_pair(env, dbc);
}

#[test]
fn integrated_connect_records_kind_and_allow_ui_false() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false"),
        "{report}"
    );
    assert_eq!(line_count(&report, "request connect"), 1, "{report}");
    free_pair(env, dbc);
}

#[test]
fn integrated_connect_records_allow_ui_true_for_prompt_complete_and_complete_required() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let schema = sidecar.dir().join("setup-schema.json");
    std::fs::write(&schema, SCHEMA).expect("write the setup schema");
    sidecar.set_setup(Some(schema.as_path()), None);
    clear_dialog();

    for completion in [
        SQL_DRIVER_PROMPT,
        SQL_DRIVER_COMPLETE,
        SQL_DRIVER_COMPLETE_REQUIRED,
    ] {
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install_dialog();
        let return_code = connect_completion(
            dbc,
            "DRIVER={flex-odbc};Trusted_Connection=yes",
            completion,
            window(1234),
        );
        clear_dialog();
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "completion {completion}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        free_pair(env, dbc);
    }

    let report = sidecar.reported();
    assert_eq!(
        line_count(&report, "auth integrated allow_ui=true"),
        3,
        "{report}"
    );
    assert_eq!(
        line_count(&report, "auth integrated allow_ui=false"),
        0,
        "{report}"
    );
}

#[test]
fn connect_records_allow_ui_false() {
    // `SQLConnect` sends no completion mode; the required family selects
    // integrated and the material carries `allow_ui = false`.
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "integrated");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "integrated");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut server = b"mock\0".to_vec();
    assert_eq!(
        connect(dbc, &mut server, None, None),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn integrated_connect_records_no_token_user_or_credential() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let sentinel = "integrated-sentinel-4f6d";
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!("DSN=mock;Trusted_Connection=yes;PWD={sentinel}");
    assert_eq!(
        connect_noprompt(dbc, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        !report.contains(sentinel),
        "the report leaked a secret: {report}"
    );
    assert!(
        !diagnostics(SQL_HANDLE_DBC, dbc).contains(sentinel),
        "diagnostics leaked a secret"
    );
    assert!(
        !sidecar.stderr_tail().contains(sentinel),
        "sidecar stderr leaked a secret"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn mock_owns_the_integrated_identity_fixture() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(
        line_count(&report, "integrated identity flex-test-integrated-identity"),
        1,
        "{report}"
    );
    // The host request carries no identity: only the fixture's own line does.
    for line in report
        .lines()
        .filter(|line| line.contains("flex-test-integrated-identity"))
    {
        assert!(
            line.starts_with("integrated identity "),
            "the host request carried the fixture identity: {line}"
        );
    }
    free_pair(env, dbc);
}

#[test]
fn prompt_cancel_returns_no_data_and_stops_the_connect() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "prompt_cancel");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_NO_DATA
    );
    assert_eq!(
        disconnect(dbc),
        SQL_ERROR,
        "a cancelled prompt must not establish a connection"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "disconnect after prompt_cancel",
    );
    free_pair(env, dbc);
}

#[test]
fn cannot_prompt_is_hy000() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "cannot_prompt");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "cannot_prompt");
    free_pair(env, dbc);
}

#[test]
fn malformed_integrated_reply_is_hy000() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "malformed");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "malformed integrated reply");
    free_pair(env, dbc);
}

#[test]
fn reject_family_integrated_is_28000() {
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "integrated");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "reject integrated");
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false")
    );
    free_pair(env, dbc);
}

#[test]
fn required_integrated_from_auth_config_selects_integrated() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "integrated");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "integrated");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn explicit_basic_with_required_integrated_is_28000_without_a_switch() {
    let sidecar = config();
    sidecar.set_mode("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "integrated");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "integrated");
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
            .any(|line| line.starts_with("auth integrated")),
        "the host switched families: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn empty_methods_list_uses_host_integrated_inference() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_METHODS", "");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "auth integrated allow_ui=false"),
        "{report}"
    );
    free_pair(env, dbc);
}

#[test]
fn connection_string_is_forwarded_unchanged() {
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let text = "DSN=mock;Trusted_Connection=yes;Encrypt=yes";
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(line_count(&report, text), 1, "{report}");
    free_pair(env, dbc);
}

#[test]
fn integrated_gate_is_hermetic() {
    // The mock scripts the identity exchange: the host performs no real SSPI,
    // network, or prompt, and no OS identity reaches the report.
    clear_dialog();
    let sidecar = config();
    sidecar.set_mode("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;Trusted_Connection=yes"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        take_scripted_dialog().is_none(),
        "no host prompt was installed or consumed"
    );

    let report = sidecar.reported();
    assert_eq!(
        line_count(&report, "integrated identity flex-test-integrated-identity"),
        1,
        "{report}"
    );
    if let Ok(user) = std::env::var("USERNAME")
        && user.len() > 2
    {
        assert!(
            !report.contains(&user),
            "the report leaked the OS user: {report}"
        );
    }
    let tail = sidecar.stderr_tail();
    assert!(!tail.contains("SSPI"), "the sidecar performed SSPI: {tail}");
    assert!(!tail.contains("NTLM"), "the sidecar performed NTLM: {tail}");
    free_pair(env, dbc);
}
