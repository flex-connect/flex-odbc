//! ABI: static data-source authentication through the real `flex_odbc.dll`.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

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
                recorded.lines().any(|line| line == "auth bearer"),
                "AccessToken selects bearer material: {recorded}"
            );
            assert!(
                !recorded.contains("access-token-sentinel"),
                "the token value is never reported: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn api_key_name_and_value_are_passed_through_to_the_sidecar() {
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
            let line = recorded
                .lines()
                .find(|line| line.starts_with("auth api_key"))
                .unwrap_or_else(|| panic!("the report records the API key: {recorded}"));
            assert_eq!(
                line, "auth api_key api-key-name-sentinel",
                "the report records the name and no location token: {recorded}"
            );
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
    with_mock_env("auth-none", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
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
                let _ = sender.send(return_code);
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
