//! ABI: static data-source authentication through the real `flex_odbc.dll`.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// The credential keys removed in favor of bare values and sidecar-owned
/// API-key placement (ADR 0009 decision 2). The replacement is `None` when the
/// sidecar owns placement.
const REMOVED_KEYS: [(&str, Option<&str>); 10] = [
    ("ApiKeyFile", Some("ApiKey")),
    ("ApiKeyEnv", Some("ApiKey")),
    ("ApiKeyLocation", None),
    ("BearerToken", Some("AccessToken")),
    ("BearerTokenFile", Some("AccessToken")),
    ("BearerTokenEnv", Some("AccessToken")),
    ("OAuth2AccessTokenFile", Some("OAuth2AccessToken")),
    ("OAuth2AccessTokenEnv", Some("OAuth2AccessToken")),
    ("OAuth2RefreshTokenFile", Some("OAuth2RefreshToken")),
    ("OAuth2RefreshTokenEnv", Some("OAuth2RefreshToken")),
];

/// The `auth-both` mock's sidecar-provided OAuth2 provider fields.
const SIDECAR_FLOW: &str = "MOCK_SIDECAR_AUTH_OAUTH2_FLOW";
const SIDECAR_CLIENT_ID: &str = "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID";
const SIDECAR_AUTHORIZATION_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT";
const SIDECAR_TOKEN_ENDPOINT: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT";
const SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT";
const SIDECAR_REDIRECT_URI: &str = "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI";
const SIDECAR_HTTP_TIMEOUT_MS: &str = "MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS";
const SIDECAR_TOKEN_RESPONSE_ACCESS_TOKEN: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN";

#[test]
fn structured_basic_auth_connects_through_the_dll() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
}

#[test]
fn sidecar_without_material_bit_reports_im001_via_diag_rec() {
    with_mock_env("auth-none", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;AccessToken=secret"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn removed_bearer_token_key_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "BearerToken=removed-bearer-sentinel"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains("BearerToken"), "{message}");
            assert!(message.contains("AccessToken"), "{message}");
            assert!(
                !message.contains("removed-bearer-sentinel"),
                "the diagnostic must name the key, never the value: {message}"
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.lines().any(|line| line == "request connect"),
                "a removed key is rejected before any connect: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn access_token_connects_through_the_dll() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "AccessToken=access-token-sentinel"),
                SQL_SUCCESS
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.contains("access-token-sentinel"),
                "the token value is never reported: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn api_key_and_name_connect_through_the_dll() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    "ApiKey=api-key-value-sentinel;ApiKeyName=api-key-name-sentinel"
                ),
                SQL_SUCCESS
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.contains("api-key-value-sentinel"),
                "the API-key value is never reported: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn api_key_name_alone_reports_im001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "ApiKeyName=api-key-name-sentinel"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
        assert!(message.contains("ApiKey"), "{message}");
        assert!(
            !message.contains("api-key-name-sentinel"),
            "the diagnostic never prints the value: {message}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn removed_credential_keys_report_im001_naming_the_replacement() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        for (key, replacement) in REMOVED_KEYS {
            let text = format!("{key}=removed-key-sentinel");
            assert_eq!(
                driver_connect(library, handles.dbc, &text),
                SQL_ERROR,
                "{key} is a hard error"
            );
            assert_eq!(
                diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                "IM001",
                "{key}"
            );
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains(key), "{key}: {message}");
            match replacement {
                Some(replacement) => assert!(message.contains(replacement), "{key}: {message}"),
                None => assert!(message.contains("placement"), "{key}: {message}"),
            }
            assert!(
                !message.contains("removed-key-sentinel"),
                "{key} never prints the value: {message}"
            );
        }
        free_pair(library, &handles);
    });
}

#[test]
fn sidecar_rejection_reports_28000_via_diag_rec() {
    with_mock_env("auth-reject", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
        free_pair(library, &handles);
    });
}

#[test]
fn auth_config_success_false_reports_its_sqlstate_via_diag_rec() {
    with_mock_env(
        "auth-config-fail",
        &[
            ("MOCK_SIDECAR_SQLSTATE", "28000"),
            ("MOCK_SIDECAR_MESSAGE", "auth configuration rejected"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                sql_connect(library, handles.dbc, "user", "password"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn auth_config_expiry_reports_hyt00_via_diag_rec() {
    with_mock_env("auth-config-hang", &[], |library| {
        let started = std::time::Instant::now();
        let handles = alloc_pair(library);
        // SAFETY: the symbol has the ODBC ABI; integer attributes pass the
        // value in ValuePtr.
        let set_attr: Symbol<SetAttrFn> = unsafe {
            library
                .get(b"SQLSetConnectAttr\0")
                .expect("SQLSetConnectAttr")
        };
        assert_eq!(
            unsafe { set_attr(handles.dbc, SQL_ATTR_LOGIN_TIMEOUT, 1usize as SqlHandle, 0) },
            SQL_SUCCESS
        );
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HYT00");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        free_pair(library, &handles);
    });
}

#[test]
fn malformed_auth_config_reply_reports_hy000_via_diag_rec() {
    with_mock_env("auth-config-malformed", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HY000");
        free_pair(library, &handles);
    });
}

#[test]
fn legacy_sidecar_still_connects_with_uid_pwd() {
    // Historical name retained: structured authentication is mandatory, so
    // Basic UID/PWD against a sidecar without `supports_auth_material` fails
    // IM001 before `auth_config` or `connect`.
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-none",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                sql_connect(library, handles.dbc, "user", "password"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.lines().any(|line| line == "request auth_config"),
                "no auth_config is sent without the material bit: {recorded}"
            );
            assert!(
                !recorded.lines().any(|line| line == "request connect"),
                "no connect is sent without the material bit: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn cancel_handle_interrupts_a_hung_connect_through_the_dll() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "cancel-hang",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);

            // SAFETY: the symbol has the ODBC ABI; integer attributes pass the
            // value in ValuePtr. A five-second login timeout bounds the connect
            // and the cancel acknowledgement.
            let set_attr: Symbol<SetAttrFn> = unsafe {
                library
                    .get(b"SQLSetConnectAttr\0")
                    .expect("SQLSetConnectAttr")
            };
            assert_eq!(
                unsafe { set_attr(handles.dbc, SQL_ATTR_LOGIN_TIMEOUT, 5usize as SqlHandle, 0) },
                SQL_SUCCESS
            );

            // SAFETY: the symbols have the ODBC ABI asserted in `common`.
            let connect: DriverConnectFn = *unsafe {
                library
                    .get::<DriverConnectFn>(b"SQLDriverConnect\0")
                    .expect("SQLDriverConnect")
            };
            let cancel: CancelHandleFn = *unsafe {
                library
                    .get::<CancelHandleFn>(b"SQLCancelHandle\0")
                    .expect("SQLCancelHandle")
            };

            let dbc_token = handles.dbc as usize;
            let (sender, receiver) = std::sync::mpsc::channel();
            let thread = std::thread::spawn(move || {
                let dbc = dbc_token as SqlHandle;
                let mut input = b"DSN=mock\0".to_vec();
                let mut output = [0u8; 128];
                // SAFETY: the input is NUL-terminated, the output is writable,
                // and the handle stays live for the test duration.
                let return_code = unsafe {
                    connect(
                        dbc,
                        std::ptr::null_mut(),
                        input.as_mut_ptr(),
                        SQL_NTS_LEN,
                        output.as_mut_ptr(),
                        output.len() as i16,
                        std::ptr::null_mut(),
                        SQL_DRIVER_NOPROMPT,
                    )
                };
                sender.send(return_code).unwrap_or(());
            });

            wait_for_report(
                &report,
                "request connect",
                std::time::Duration::from_secs(10),
            );
            // SAFETY: the DBC is live and a connect is in flight.
            assert_eq!(
                unsafe { cancel(SQL_HANDLE_DBC, handles.dbc) },
                SQL_SUCCESS,
                "the cancel is acknowledged"
            );
            let return_code = receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("the cancelled connect returns");
            assert_eq!(return_code, SQL_ERROR, "the cancelled connect fails");
            thread.join().expect("the connect thread finishes");
            assert_eq!(
                diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                "HY008",
                "the original call reports cancellation"
            );

            // The DBC stayed allocated: freeing it succeeds.
            free_pair(library, &handles);
        },
    );
}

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
fn out_connection_string_redacts_oauth2_secrets_via_dll() {
    with_mock_env(
        "auth-both",
        &[
            (SIDECAR_FLOW, "client_credentials"),
            (SIDECAR_CLIENT_ID, "abi-redact"),
            (SIDECAR_TOKEN_ENDPOINT, "https://abi.invalid/token"),
            (SIDECAR_HTTP_TIMEOUT_MS, "500"),
        ],
        |library| {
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
            let handles = alloc_pair(library);
            let text = "DSN=mock;OAuth2ClientSecret=secret;\
                 OAuth2DiscoveryUrl=https://explicit.invalid/oidc-config";
            assert_eq!(driver_connect(library, handles.dbc, text), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(message.contains("OAuth2DiscoveryUrl"), "{message}");
            assert!(
                message.contains("sidecar owns OAuth2 provider configuration"),
                "{message}"
            );
            assert!(
                !message.contains("https://explicit.invalid/oidc-config"),
                "the diagnostic never prints the value: {message}"
            );
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(!recorded.contains("request auth_config"), "{recorded}");
            assert!(!recorded.contains("request connect"), "{recorded}");
            free_pair(library, &handles);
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
