//! ABI: OAuth2 connect wiring through the real `flex_odbc.dll`.
//!
//! The ABI tier cannot install the SDK's scripted HTTP or browser seams, so
//! these cases use the sidecar-provided `auth_config` provider fields
//! (`MOCK_SIDECAR_AUTH_OAUTH2_*`), host-side OAuth2 keys, and the pre-network
//! paths. Build the driver and the mock sidecar first (`scripts/test.ps1` does
//! both). Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// A throwaway cache root, so a previous run's protected entry cannot decide a
/// connect in this process.
fn isolated_cache_root() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let text = dir.path().display().to_string();
    (dir, text)
}

/// The `auth-both` mock's sidecar-provided OAuth2 provider fields.
const SIDECAR_FLOW: &str = "MOCK_SIDECAR_AUTH_OAUTH2_FLOW";
const SIDECAR_CLIENT_ID: &str = "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID";
const SIDECAR_ISSUER: &str = "MOCK_SIDECAR_AUTH_OAUTH2_ISSUER";
const SIDECAR_DISCOVERY_URL: &str = "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL";
const SIDECAR_AUTHORIZATION_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT";
const SIDECAR_TOKEN_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT";
const SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT";
const SIDECAR_REDIRECT_URI: &str = "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI";
const SIDECAR_HTTP_TIMEOUT_MS: &str = "MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS";
const SIDECAR_TOKEN_RESPONSE_ACCESS_TOKEN: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN";

#[test]
fn oauth2_noprompt_without_a_token_reports_28000_via_diag_rec() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[
            ("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str()),
            (SIDECAR_FLOW, "authorization_code"),
            (SIDECAR_CLIENT_ID, "abi-noprompt"),
            (
                SIDECAR_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/authorize",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // Both endpoints are explicit, so no discovery or network request
            // is attempted; NOPROMPT refuses the interactive authorization-code
            // flow.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2ClientSecret=abi-secret"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn oauth2_discovery_network_failure_reports_08001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-discovery"),
            (SIDECAR_ISSUER, "https://127.0.0.1:1"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // No token endpoint, so discovery targets the unreachable issuer.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2ClientSecret=abi-secret"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn pre_acquired_access_token_connects_without_network() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-pre-acquired"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2AccessToken=abi-pre-acquired-token"
                ),
                SQL_SUCCESS
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn supplied_ca_key_reports_im001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        for key in ["OAuth2CaFile", "OAuth2CaCert"] {
            let text = format!("OAuth2AccessToken=pre-acquired;{key}=supplied-ca-value");
            assert_eq!(
                driver_connect(library, handles.dbc, &text),
                SQL_ERROR,
                "{key} is not supported"
            );
            assert_eq!(
                diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                "IM001",
                "{key}"
            );
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains(key), "{key}: {message}");
            assert!(
                message.contains("system trust store"),
                "the diagnostic names the system store: {message}"
            );
        }
        free_pair(library, &handles);
    });
}

#[test]
fn invalid_proxy_value_reports_im001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-proxy"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            for proxy in ["not-a-url", "https://127.0.0.1:3128"] {
                let text = format!("DSN=mock;OAuth2AccessToken=pre-acquired;OAuth2Proxy={proxy}");
                assert_eq!(
                    driver_connect(library, handles.dbc, &text),
                    SQL_ERROR,
                    "proxy {proxy:?} is invalid"
                );
                assert_eq!(
                    diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                    "IM001",
                    "proxy {proxy:?}"
                );
                let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
                assert!(
                    message.contains("OAuth2Proxy"),
                    "the diagnostic names the key: {message}"
                );
            }
            free_pair(library, &handles);
        },
    );
}

#[test]
fn device_code_noprompt_without_a_token_reports_28000_via_diag_rec() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[
            ("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str()),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2"),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-device-noprompt"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://device.invalid/device",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock;"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn device_code_sqlconnect_without_a_token_reports_28000() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[
            ("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str()),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2"),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-device-sqlconnect"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://device.invalid/device",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            // SQLConnect carries only DSN/UID/PWD; the sidecar provider selects
            // the device flow.
            let values: BTreeMap<String, String> = [("Server".to_owned(), "mock".to_owned())]
                .into_iter()
                .collect();
            seed_user_dsn("device-sqlconnect", &values);

            let handles = alloc_pair(library);
            assert_eq!(
                sql_connect_to(library, handles.dbc, "device-sqlconnect", "", ""),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn device_code_missing_device_endpoint_reports_im001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2"),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-device-missing"),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock;"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(
                message.contains("device_authorization_endpoint"),
                "the diagnostic names the missing provider field: {message}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn device_code_pre_acquired_access_token_connects_without_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-device-pre-acquired"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://device.invalid/device",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // A pre-acquired token short-circuits the device flow: no device
            // authorization request, no discovery, and no token request.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2AccessToken=device-token-sentinel"
                ),
                SQL_SUCCESS
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.contains("device-token-sentinel"),
                "the token value is never reported: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn unusable_oauth_cache_root_does_not_fail_a_pre_acquired_token_connect() {
    // A file where the cache directory should be makes every store operation
    // fail; persistence is best-effort and must not fail the connect.
    let dir = tempfile::tempdir().expect("tempdir");
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"not a directory").expect("write blocker");
    let cache_root = blocker.join("cache").display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str()),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-cache-fallback"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://device.invalid/device",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2AccessToken=cache-fallback-token"
                ),
                SQL_SUCCESS
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn oauth2_rejection_without_refresh_capability_is_28000_via_diag_rec() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-reject-no-refresh",
        &[
            ("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000"),
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-refresh-gate"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "DSN=mock;OAuth2AccessToken=abi-refresh-gate"
                ),
                SQL_SUCCESS
            );

            // SAFETY: the symbols have the ODBC ABI asserted in `common`.
            let alloc: Symbol<AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the output pointer is writable and the connection is live.
            assert_eq!(
                unsafe { alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt) },
                SQL_SUCCESS
            );
            let exec: Symbol<ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let mut text = b"SELECT 1\0".to_vec();
            // SAFETY: the text is NUL-terminated and the statement is live.
            assert_eq!(
                unsafe { exec(stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32) },
                SQL_ERROR
            );
            assert_eq!(
                diag_state(library, SQL_HANDLE_STMT, stmt),
                "28000",
                "the capability-gated rejection is surfaced unchanged"
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.contains("request refresh_auth"),
                "a sidecar without the bit must never receive refresh_auth: {recorded}"
            );

            let free: Symbol<FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
            free_pair(library, &handles);
        },
    );
}

#[test]
fn non_https_sidecar_discovery_url_reports_im001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-sidecar-discovery-non-https"),
            (SIDECAR_DISCOVERY_URL, "http://127.0.0.1:1/oidc-config"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // No explicit endpoint or discovery point, so only the sidecar's
            // non-https discovery URL can resolve the flow.
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2ClientSecret=secret"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains("discovery_url"), "{message}");
            assert!(
                message.contains("https"),
                "the diagnostic names the non-https defect: {message}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn sidecar_discovery_url_network_failure_reports_08001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-sidecar-discovery-network"),
            (SIDECAR_DISCOVERY_URL, "https://127.0.0.1:1/oidc-config"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // With no explicit discovery point or endpoint, 08001 proves the
            // sidecar value became the discovery point; a missing point is
            // IM001 before any request.
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2ClientSecret=secret"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn sidecar_full_provider_config_skips_discovery() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[
            ("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str()),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2"),
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-sidecar-full-provider"),
            (
                SIDECAR_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/authorize",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/device",
            ),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // The sidecar advertises no discovery_url or issuer, so no discovery
            // point exists; its endpoints satisfy the device flow, which NOPROMPT
            // refuses as interactive. A discovery attempt would be IM001.
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock;"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn sidecar_discovery_url_wins_over_sidecar_issuer() {
    // The provider discovery URL is non-https while the issuer is an
    // unreachable https URL: IM001 proves the discovery URL is the discovery
    // point (the issuer would have been 08001).
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-discovery-wins"),
            (SIDECAR_ISSUER, "https://127.0.0.1:1"),
            (SIDECAR_DISCOVERY_URL, "http://127.0.0.1:1/oidc-config"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2ClientSecret=secret"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn sidecar_owned_oauth2_key_reports_im001_via_diag_rec() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            for (key, value) in [
                ("OAuth2Preset", "client_credentials"),
                ("OAuth2Flow", "client_credentials"),
                ("OAuth2Scope", "explicit-scope"),
                ("OAuth2DiscoveryUrl", "https://explicit.invalid/oidc-config"),
                ("OAuth2HttpTimeoutMs", "1234"),
            ] {
                let handles = alloc_pair(library);
                let text = format!("DSN=mock;OAuth2ClientSecret=secret;{key}={value}");
                assert_eq!(
                    driver_connect(library, handles.dbc, &text),
                    SQL_ERROR,
                    "{key}"
                );
                assert_eq!(
                    diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                    "IM001",
                    "{key}"
                );
                let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
                assert!(message.contains(key), "{key}: {message}");
                assert!(
                    message.contains("sidecar owns OAuth2 provider configuration"),
                    "{key}: {message}"
                );
                assert!(!message.contains(value), "{key}: {message}");
                free_pair(library, &handles);
            }
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(!recorded.contains("request auth_config"), "{recorded}");
            assert!(!recorded.contains("request connect"), "{recorded}");
        },
    );
}

#[test]
fn material_only_sidecar_oauth2_reports_im001_via_diag_rec() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-material-only",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            for text in [
                "DSN=mock;OAuth2AccessToken=literal",
                "DSN=mock;OAuth2ClientSecret=secret",
            ] {
                let handles = alloc_pair(library);
                assert_eq!(
                    driver_connect(library, handles.dbc, text),
                    SQL_ERROR,
                    "{text}"
                );
                assert_eq!(
                    diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                    "IM001",
                    "{text}"
                );
                free_pair(library, &handles);
            }
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(!recorded.contains("request auth_config"), "{recorded}");
            assert!(!recorded.contains("request connect"), "{recorded}");
        },
    );
}

#[test]
fn empty_methods_or_absent_provider_oauth2_reports_im001_via_diag_rec() {
    // Empty methods list.
    with_mock_env("auth-config-empty", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });

    // Provider-less reply.
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn invalid_provider_value_reports_im001_via_diag_rec() {
    // Out-of-enum default_flow.
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "not_a_flow"),
            (SIDECAR_CLIENT_ID, "abi-invalid"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );

    // Non-https endpoint.
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-invalid"),
            (SIDECAR_TOKEN_ENDPOINT, "http://abi.invalid/token"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );

    // Invalid redirect_uri.
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "authorization_code"),
            (SIDECAR_CLIENT_ID, "abi-invalid"),
            (
                SIDECAR_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/authorize",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_REDIRECT_URI, "myapp:/callback"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );

    // Reserved cross-name token_response_fields.
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-invalid"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_TOKEN_RESPONSE_ACCESS_TOKEN, "refresh_token"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2AccessToken=literal"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn device_code_with_client_secret_reports_im001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "device_code"),
            (SIDECAR_CLIENT_ID, "abi-device-secret"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://device.invalid/device",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://token.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;OAuth2ClientSecret=secret"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );
}
