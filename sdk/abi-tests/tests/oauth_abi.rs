//! ABI: OAuth2 connect wiring through the real `flex_odbc.dll`.
//!
//! The ABI tier cannot install the SDK's scripted HTTP or browser seams, so
//! these cases use only explicit connection-string configuration and the
//! pre-network paths. Build the driver and the mock sidecar first
//! (`scripts/test.ps1` does both). Override the DLL location with
//! `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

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
const SIDECAR_DISCOVERY_URL: &str = "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL";
const SIDECAR_AUTHORIZATION_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT";
const SIDECAR_TOKEN_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT";
const SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT";

/// Connect with `SQLDriverConnect` and return the echoed completed string.
fn driver_connect_echo(library: &Library, dbc: SqlHandle, text: &str) -> (SqlReturn, String) {
    let connect: Symbol<DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 512];
    let mut length: i16 = 0;
    // SAFETY: the input is NUL-terminated, the output buffer is writable, and
    // the handle is live.
    let return_code = unsafe {
        connect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            &mut length,
            SQL_DRIVER_NOPROMPT,
        )
    };
    let length = (length.max(0) as usize).min(output.len());
    (
        return_code,
        String::from_utf8_lossy(&output[..length]).into_owned(),
    )
}

#[test]
fn oauth2_noprompt_without_a_token_reports_28000_via_diag_rec() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str())],
        |library| {
            let handles = alloc_pair(library);
            // Both endpoints are explicit, so no discovery or network request
            // is attempted; NOPROMPT refuses the interactive authorization-code
            // flow.
            let connection_string = "OAuth2ClientId=abi-noprompt;\
                 OAuth2AuthorizationEndpoint=https://abi.invalid/authorize;\
                 OAuth2TokenEndpoint=https://abi.invalid/token";
            assert_eq!(
                driver_connect(library, handles.dbc, connection_string),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn oauth2_discovery_network_failure_reports_08001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        // No token endpoint, so discovery targets the unreachable issuer.
        let connection_string = "OAuth2Preset=oidc;\
             OAuth2Issuer=https://127.0.0.1:1;\
             OAuth2ClientId=abi-discovery;\
             OAuth2HttpTimeoutMs=500";
        assert_eq!(
            driver_connect(library, handles.dbc, connection_string),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
        free_pair(library, &handles);
    });
}

#[test]
fn pre_acquired_access_token_connects_without_network() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "OAuth2AccessToken=abi-pre-acquired-token"
            ),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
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
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        for proxy in ["not-a-url", "https://127.0.0.1:3128"] {
            let text = format!("OAuth2AccessToken=pre-acquired;OAuth2Proxy={proxy}");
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
    });
}

/// The explicit device-code keys shared by the ABI cases; no network endpoint
/// is reachable and every connect in these cases fails or short-circuits before
/// a request.
fn device_code_keys(unique: &str) -> Vec<(String, String)> {
    [
        ("OAuth2Flow", "device_code"),
        ("OAuth2ClientId", unique),
        (
            "OAuth2DeviceAuthorizationEndpoint",
            "https://device.invalid/device",
        ),
        ("OAuth2TokenEndpoint", "https://token.invalid/token"),
        ("OAuth2HttpTimeoutMs", "500"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

#[test]
fn device_code_noprompt_without_a_token_reports_28000_via_diag_rec() {
    let (_cache, cache_root) = isolated_cache_root();
    with_mock_env(
        "auth-both",
        &[("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str())],
        |library| {
            let handles = alloc_pair(library);
            let connection_string = "OAuth2Flow=device_code;\
                 OAuth2ClientId=abi-device-noprompt;\
                 OAuth2DeviceAuthorizationEndpoint=https://device.invalid/device;\
                 OAuth2TokenEndpoint=https://token.invalid/token;\
                 OAuth2HttpTimeoutMs=500";
            assert_eq!(
                driver_connect(library, handles.dbc, connection_string),
                SQL_ERROR
            );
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
        &[("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str())],
        |library| {
            // SQLConnect carries only DSN/UID/PWD, so seed a DSN that selects
            // the device flow.
            let values: BTreeMap<String, String> = device_code_keys("abi-device-sqlconnect")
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
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        let connection_string = "OAuth2Flow=device_code;\
             OAuth2ClientId=abi-device-missing;\
             OAuth2TokenEndpoint=https://token.invalid/token";
        assert_eq!(
            driver_connect(library, handles.dbc, connection_string),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
        assert!(
            message.contains("OAuth2DeviceAuthorizationEndpoint"),
            "the diagnostic names the missing key: {message}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn device_code_pre_acquired_access_token_connects_without_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            // A pre-acquired token short-circuits the device flow: no device
            // authorization request, no discovery, and no token request.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2Flow=device_code;OAuth2AccessToken=device-token-sentinel"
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
        &[("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_root.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2Flow=device_code;OAuth2AccessToken=cache-fallback-token"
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
        "auth-material-only",
        &[
            ("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000"),
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "OAuth2AccessToken=abi-refresh-gate"),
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
        &[(SIDECAR_DISCOVERY_URL, "http://127.0.0.1:1/oidc-config")],
        |library| {
            let handles = alloc_pair(library);
            // No explicit endpoint or discovery point, so only the sidecar's
            // non-https discovery URL can resolve the flow.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2ClientId=abi-sidecar-discovery-non-https"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains("OAuth2DiscoveryUrl"), "{message}");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn sidecar_discovery_url_network_failure_reports_08001_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[(SIDECAR_DISCOVERY_URL, "https://127.0.0.1:1/oidc-config")],
        |library| {
            let handles = alloc_pair(library);
            // With no explicit discovery point or endpoint, 08001 proves the
            // sidecar value became the discovery point; a missing point is
            // IM001 before any request.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2ClientId=abi-sidecar-discovery-network;OAuth2HttpTimeoutMs=500"
                ),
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
            (
                SIDECAR_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/authorize",
            ),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (
                SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
                "https://abi.invalid/device",
            ),
        ],
        |library| {
            let handles = alloc_pair(library);
            // The sidecar advertises no discovery_url or issuer, so no discovery
            // point exists; its endpoints satisfy the device flow, which NOPROMPT
            // refuses as interactive. A discovery attempt would be IM001.
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2Flow=device_code;OAuth2ClientId=abi-sidecar-full-provider"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn explicit_discovery_url_wins_over_sidecar_provider() {
    // (a) Explicit non-https discovery URL while the sidecar advertises an
    // unreachable https one: IM001 proves the explicit value won (the sidecar
    // would have been 08001).
    with_mock_env(
        "auth-both",
        &[(SIDECAR_DISCOVERY_URL, "https://127.0.0.1:1/oidc-config")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2ClientId=abi-explicit-discovery;\
                     OAuth2DiscoveryUrl=http://127.0.0.1:1/oidc;\
                     OAuth2HttpTimeoutMs=500"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            free_pair(library, &handles);
        },
    );

    // (b) Explicit unreachable https discovery URL while the sidecar advertises
    // a non-https one: 08001 proves the explicit value won (the sidecar would
    // have been IM001).
    with_mock_env(
        "auth-both",
        &[(SIDECAR_DISCOVERY_URL, "http://127.0.0.1:1/oidc-config")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "OAuth2ClientId=abi-explicit-discovery;\
                     OAuth2DiscoveryUrl=https://127.0.0.1:1/oidc;\
                     OAuth2HttpTimeoutMs=500"
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn driver_connect_output_redacts_oauth2_secrets() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        let input = "DSN=mock;PWD=app-password;\
             OAuth2AccessToken=app-access-token;\
             OAuth2RefreshToken=app-refresh-token;\
             OAuth2ClientSecret=app-client-secret";
        let (return_code, echo) = driver_connect_echo(library, handles.dbc, input);
        assert_eq!(return_code, SQL_SUCCESS, "{echo}");
        assert_eq!(
            echo,
            "DSN=mock;PWD=app-password;\
             OAuth2AccessToken=***;\
             OAuth2RefreshToken=***;\
             OAuth2ClientSecret=***"
        );
        assert!(
            echo.contains("PWD=app-password"),
            "PWD is echoed unchanged: {echo}"
        );
        for secret in ["app-access-token", "app-refresh-token", "app-client-secret"] {
            assert!(!echo.contains(secret), "the echo redacts {secret}: {echo}");
        }
        free_pair(library, &handles);
    });
}
