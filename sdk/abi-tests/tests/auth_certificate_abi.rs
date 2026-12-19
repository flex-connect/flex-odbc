//! ABI: client-certificate data-source authentication through the real
//! `flex_odbc.dll` (ADR 0011).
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

const THUMBPRINT: &str = "0123456789abcdef0123456789abcdef01234567";
const CERTIFICATE_FILE: &str = r"C:\flex-test\client.pfx";
const PASSWORD_SENTINEL: &str = "flex-test-certificate-password-sentinel";

/// A short `SQL_ATTR_LOGIN_TIMEOUT` bounds a scripted hold.
fn set_login_timeout(library: &Library, dbc: SqlHandle, seconds: usize) {
    // SAFETY: the symbol has the ODBC ABI; integer attributes pass the value
    // in ValuePtr.
    let set_attr: Symbol<SetAttrFn> = unsafe {
        library
            .get(b"SQLSetConnectAttr\0")
            .expect("SQLSetConnectAttr")
    };
    assert_eq!(
        unsafe { set_attr(dbc, SQL_ATTR_LOGIN_TIMEOUT, seconds as SqlHandle, 0) },
        SQL_SUCCESS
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

fn no_connect_was_sent(report: &std::path::Path) {
    let recorded = std::fs::read_to_string(report).unwrap_or_default();
    assert!(
        !recorded.lines().any(|line| line == "request connect"),
        "no connect may be sent: {recorded}"
    );
}

#[test]
fn certificate_store_connect_returns_success_through_the_dll() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
            ),
            SQL_SUCCESS,
            "{}",
            diag_message(library, SQL_HANDLE_DBC, handles.dbc)
        );
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_file_connect_returns_success_through_the_dll() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                &format!("DSN=mock;CertificateFile={CERTIFICATE_FILE}")
            ),
            SQL_SUCCESS,
            "{}",
            diag_message(library, SQL_HANDLE_DBC, handles.dbc)
        );
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_both_sources_reports_im001_via_diag_rec() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                &format!(
                    "DSN=mock;CertificateThumbprint={THUMBPRINT};CertificateFile={CERTIFICATE_FILE}"
                )
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_no_source_key_reports_im001_via_diag_rec() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                r"DSN=mock;CertificateKeyFile=C:\flex-test\client.key"
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_store_alone_reports_im001_via_diag_rec() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "DSN=mock;CertificateStore=CurrentUser"
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_without_the_bit_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-record",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT", "1"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            no_connect_was_sent(&report);
            free_pair(library, &handles);
        },
    );
}

#[test]
fn required_certificate_without_the_bit_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT", "1"),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "certificate"),
            ("MOCK_SIDECAR_AUTH_METHODS", "certificate"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            no_connect_was_sent(&report);
            free_pair(library, &handles);
        },
    );
}

#[test]
fn required_certificate_without_a_selector_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "certificate"),
            ("MOCK_SIDECAR_AUTH_METHODS", "certificate"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let message = diag_message(library, SQL_HANDLE_DBC, handles.dbc);
            assert!(
                message.contains("CertificateThumbprint") && message.contains("CertificateFile"),
                "the diagnostic names both keys: {message}"
            );
            no_connect_was_sent(&report);
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_store_outcomes_report_im001_via_diag_rec() {
    for outcome in ["store_missing", "store_ambiguous", "store_no_key"] {
        with_mock_env(
            "auth-record",
            &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", outcome)],
            |library| {
                let handles = alloc_pair(library);
                assert_eq!(
                    driver_connect(
                        library,
                        handles.dbc,
                        &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                    ),
                    SQL_ERROR,
                    "outcome {outcome}"
                );
                assert_eq!(
                    diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                    "IM001",
                    "outcome {outcome}"
                );
                free_pair(library, &handles);
            },
        );
    }
}

#[test]
fn certificate_file_outcomes_report_im001_via_diag_rec() {
    for outcome in [
        "file_unreadable",
        "file_malformed",
        "file_missing_key",
        "file_key_mismatch",
        "file_bad_password",
        "file_insecure_dacl",
    ] {
        with_mock_env(
            "auth-record",
            &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", outcome)],
            |library| {
                let handles = alloc_pair(library);
                assert_eq!(
                    driver_connect(
                        library,
                        handles.dbc,
                        &format!("DSN=mock;CertificateFile={CERTIFICATE_FILE}")
                    ),
                    SQL_ERROR,
                    "outcome {outcome}"
                );
                assert_eq!(
                    diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                    "IM001",
                    "outcome {outcome}"
                );
                free_pair(library, &handles);
            },
        );
    }
}

#[test]
fn certificate_malformed_wire_reports_hy000_via_diag_rec() {
    with_mock_env(
        "auth-record",
        &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", "malformed")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HY000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_handshake_rejection_reports_08001_via_diag_rec() {
    with_mock_env(
        "auth-record",
        &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", "handshake_08001")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_principal_rejection_reports_28000_via_diag_rec() {
    with_mock_env(
        "auth-record",
        &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", "reject_28000")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_mid_session_rejection_reports_28000_via_diag_rec() {
    with_mock_env(
        "auth-record",
        &[("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_SUCCESS,
                "{}",
                diag_message(library, SQL_HANDLE_DBC, handles.dbc)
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
            assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "28000");

            // SAFETY: the statement is live.
            let free: Symbol<FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_login_timeout_reports_hyt00_via_diag_rec() {
    with_mock_env(
        "auth-record",
        &[("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", "hold")],
        |library| {
            let handles = alloc_pair(library);
            set_login_timeout(library, handles.dbc, 1);
            let started = std::time::Instant::now();
            assert_eq!(
                driver_connect(
                    library,
                    handles.dbc,
                    &format!("DSN=mock;CertificateThumbprint={THUMBPRINT}")
                ),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HYT00");
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
            free_pair(library, &handles);
        },
    );
}

#[test]
fn cancel_handle_during_certificate_connect_reports_hy008() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-record",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME", "hold"),
            ("MOCK_SIDECAR_AUTH_CERTIFICATE_CANCEL", "1"),
        ],
        |library| {
            let handles = alloc_pair(library);
            set_login_timeout(library, handles.dbc, 5);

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
                let mut input =
                    format!("DSN=mock;CertificateThumbprint={THUMBPRINT}\0").into_bytes();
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
            assert_eq!(return_code, SQL_ERROR);
            thread.join().expect("the connect thread finishes");
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HY008");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn certificate_echo_redacts_the_password_through_the_dll() {
    with_mock_env("auth-record", &[], |library| {
        let handles = alloc_pair(library);
        let input = format!(
            "DSN=mock;CertificateFile={CERTIFICATE_FILE};CertificatePassword={PASSWORD_SENTINEL}"
        );
        let (return_code, echo) = driver_connect_echo(library, handles.dbc, &input);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diag_message(library, SQL_HANDLE_DBC, handles.dbc)
        );
        assert_eq!(
            echo,
            format!("DSN=mock;CertificateFile={CERTIFICATE_FILE};CertificatePassword=***")
        );
        assert!(
            !echo.contains(PASSWORD_SENTINEL),
            "the echo never carries the password: {echo}"
        );
        free_pair(library, &handles);
    });
}
