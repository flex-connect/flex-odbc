//! ABI: secret connection-string segments never reach the sidecar.
//!
//! The mock records every received connection-string frame only when
//! `MOCK_SIDECAR_RECORD_CONNECTION_STRING` names a test-owned file.

#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use std::path::{Path, PathBuf};

use common::*;

const RECORD: &str = "MOCK_SIDECAR_RECORD_CONNECTION_STRING";
const TOKEN_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT";

fn record_file(dir: &tempfile::TempDir) -> (PathBuf, String) {
    let path = dir.path().join("connection-strings.txt");
    let text = path.display().to_string();
    (path, text)
}

fn recorded(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn assert_line_without_sentinel(recorded: &str, kind: &str, sentinel: &str) {
    let line = recorded
        .lines()
        .find(|line| line.starts_with(&format!("connection_string {kind} ")))
        .unwrap_or_else(|| panic!("no {kind} connection-string line: {recorded}"));
    assert!(
        !line.contains(sentinel),
        "the {kind} line leaked {sentinel}: {line}"
    );
}

#[test]
fn oauth2_client_secret_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "DSN=mock;OAuth2ClientSecret=SENTINEL-oauth2-client-secret",
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-oauth2-client-secret");
        assert!(
            !text.contains("SENTINEL-oauth2-client-secret"),
            "sentinel reached the sidecar: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn oauth2_refresh_token_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "DSN=mock;OAuth2RefreshToken=SENTINEL-oauth2-refresh-token",
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-oauth2-refresh-token");
        assert!(
            !text.contains("SENTINEL-oauth2-refresh-token"),
            "sentinel reached the sidecar: {text}"
        );
        assert!(
            !text
                .lines()
                .any(|line| line.starts_with("connection_string connect ")),
            "no connect frame is sent: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn oauth2_access_token_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env(
        "auth-both",
        &[
            (RECORD, record_text.as_str()),
            (TOKEN_ENDPOINT, "https://token.invalid/token"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2AccessToken=SENTINEL-oauth2-access-token",
                ),
                SQL_SUCCESS,
                "{}",
                diag_message(library, SQL_HANDLE_DBC, handles.dbc)
            );
            let text = recorded(&path);
            for kind in ["auth_config", "connect"] {
                assert_line_without_sentinel(&text, kind, "SENTINEL-oauth2-access-token");
            }
            assert!(
                !text.contains("SENTINEL-oauth2-access-token"),
                "sentinel reached the sidecar: {text}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_password_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        let _ = driver_connect(
            library,
            handles.dbc,
            r"DSN=mock;CertificateFile=C:\temp\x.pfx;CertificatePassword=SENTINEL-certificate-password",
        );
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-certificate-password");
        assert!(
            !text.contains("SENTINEL-certificate-password"),
            "sentinel reached the sidecar: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn pwd_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        let _ = driver_connect(library, handles.dbc, "DSN=mock;UID=u;PWD=SENTINEL-pwd");
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-pwd");
        assert!(
            !text.contains("SENTINEL-pwd"),
            "sentinel reached the sidecar: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn api_key_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        let _ = driver_connect(library, handles.dbc, "DSN=mock;ApiKey=SENTINEL-api-key");
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-api-key");
        assert!(
            !text.contains("SENTINEL-api-key"),
            "sentinel reached the sidecar: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn access_token_sentinel_never_reaches_the_sidecar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (path, record_text) = record_file(&dir);
    with_mock_env("auth-both", &[(RECORD, record_text.as_str())], |library| {
        let handles = alloc_pair(library);
        let _ = driver_connect(
            library,
            handles.dbc,
            "DSN=mock;AccessToken=SENTINEL-access-token",
        );
        let text = recorded(&path);
        assert_line_without_sentinel(&text, "auth_config", "SENTINEL-access-token");
        assert!(
            !text.contains("SENTINEL-access-token"),
            "sentinel reached the sidecar: {text}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn auth_material_sentinel_never_appears_in_diagnostics_or_report() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            (TOKEN_ENDPOINT, "https://token.invalid/token"),
        ],
        |library| {
            let connections = [
                ("SENTINEL-diag-pwd", "DSN=mock;UID=u;PWD=SENTINEL-diag-pwd"),
                ("SENTINEL-diag-api", "DSN=mock;ApiKey=SENTINEL-diag-api"),
                (
                    "SENTINEL-diag-bearer",
                    "DSN=mock;AccessToken=SENTINEL-diag-bearer",
                ),
                (
                    "SENTINEL-diag-cert",
                    r"DSN=mock;CertificateFile=C:\temp\x.pfx;CertificatePassword=SENTINEL-diag-cert",
                ),
                (
                    "SENTINEL-diag-oauth-client",
                    "DSN=mock;OAuth2ClientSecret=SENTINEL-diag-oauth-client",
                ),
                (
                    "SENTINEL-diag-oauth-refresh",
                    "DSN=mock;OAuth2RefreshToken=SENTINEL-diag-oauth-refresh",
                ),
                (
                    "SENTINEL-diag-oauth-access",
                    "DSN=mock;OAuth2AccessToken=SENTINEL-diag-oauth-access",
                ),
            ];
            let mut diagnostics_text = String::new();
            for (sentinel, connection) in connections {
                let handles = alloc_pair(library);
                let return_code = driver_connect(library, handles.dbc, connection);
                assert!(
                    return_code == SQL_SUCCESS || return_code == SQL_ERROR,
                    "{sentinel}: unexpected return {return_code}"
                );
                if return_code != SQL_SUCCESS {
                    let state = diag_state(library, SQL_HANDLE_DBC, handles.dbc);
                    let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
                    assert!(!state.contains(sentinel), "{sentinel}: {state}");
                    assert!(!message.contains(sentinel), "{sentinel}: {message}");
                    diagnostics_text.push_str(&state);
                    diagnostics_text.push_str(&message);
                }
                free_pair(library, &handles);
            }
            let report_lines = std::fs::read_to_string(&report).unwrap_or_default();
            for (sentinel, _) in connections {
                assert!(
                    !diagnostics_text.contains(sentinel),
                    "diagnostic leaked {sentinel}: {diagnostics_text}"
                );
                assert!(
                    !report_lines.contains(sentinel),
                    "mock report leaked {sentinel}: {report_lines}"
                );
            }
        },
    );
}
