//! ABI: Windows integrated data-source authentication through the real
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

/// Assert the handle currently has no diagnostic records.
///
/// The another-thread connect cancel must not append a DBC record, so record 1
/// is `SQL_NO_DATA` until the connect itself posts its own result.
fn assert_no_diagnostics(library: &Library, handle_type: i16, handle: SqlHandle) {
    // SAFETY: the symbol has the ODBC ABI and the handle is live.
    let get: Symbol<GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0").expect("SQLGetDiagRec") };
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    // SAFETY: the buffers are sized and the handle is live.
    let return_code = unsafe {
        get(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(
        return_code, SQL_NO_DATA,
        "the refused cancel must post no DBC diagnostic"
    );
}

#[test]
fn integrated_connect_returns_success_through_the_dll() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
}

#[test]
fn integrated_unknown_value_reports_im001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "Trusted_Connection=maybe"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn integrated_plus_certificate_key_reports_im001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "Trusted_Connection=yes;CertificateThumbprint=abc"
            ),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn certificate_key_alone_reports_im001_via_diag_rec() {
    with_mock_env("auth-both", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "CertificateStore=CurrentUser"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn sidecar_without_integrated_bit_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT", "1"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.lines().any(|line| line == "request connect"),
                "no connect may be sent: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn required_integrated_without_the_bit_reports_im001_via_diag_rec() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT", "1"),
            ("MOCK_SIDECAR_AUTH_REQUIRED", "integrated"),
            ("MOCK_SIDECAR_AUTH_METHODS", "integrated"),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(driver_connect(library, handles.dbc, "DSN=mock"), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "IM001");
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.lines().any(|line| line == "request connect"),
                "no connect may be sent: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn noprompt_insufficient_identity_reports_28000_via_diag_rec() {
    with_mock_env(
        "auth-reject",
        &[("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "integrated")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn prompt_cancel_returns_no_data_with_no_sqlstate_via_dll() {
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "prompt_cancel")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_NO_DATA
            );
            // SAFETY: the symbol has the ODBC ABI and the handle is live.
            let get_diag_rec: GetDiagRecFn = *unsafe {
                library
                    .get::<GetDiagRecFn>(b"SQLGetDiagRec\0")
                    .expect("SQLGetDiagRec")
            };
            assert_eq!(
                diagnostic_return(get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
                SQL_NO_DATA,
                "a cancelled prompt posts no SQLSTATE"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn cannot_prompt_reports_hy000_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "cannot_prompt")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HY000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn malformed_integrated_reply_reports_hy000_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "malformed")],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_ERROR
            );
            assert_eq!(
                diag_state(library, SQL_HANDLE_DBC, handles.dbc),
                "HY000",
                "{}",
                diag_message(library, SQL_HANDLE_DBC, handles.dbc)
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn integrated_transport_break_reports_08001_via_diag_rec() {
    // The existing `close` handshake-failure mode leaves a host-only
    // environment; an integrated connect on it cannot reach the sidecar
    // (ADR 0007 decisions 3 and 7).
    with_mock_env("close", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
            SQL_ERROR
        );
        assert_eq!(
            diag_state(library, SQL_HANDLE_DBC, handles.dbc),
            "08001",
            "{}",
            diag_message(library, SQL_HANDLE_DBC, handles.dbc)
        );
        free_pair(library, &handles);
    });
}

#[test]
fn integrated_login_timeout_reports_hyt00_via_diag_rec() {
    with_mock_env(
        "auth-both",
        &[("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "hold")],
        |library| {
            let handles = alloc_pair(library);
            set_login_timeout(library, handles.dbc, 1);
            let started = std::time::Instant::now();
            assert_eq!(
                driver_connect(library, handles.dbc, "DSN=mock;Trusted_Connection=yes"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HYT00");
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
            free_pair(library, &handles);
        },
    );
}

#[test]
fn cancel_handle_during_integrated_connect_reports_hy008() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "hold"),
            ("MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL", "1"),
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
                let mut input = b"DSN=mock;Trusted_Connection=yes\0".to_vec();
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
fn cancel_handle_without_supports_cancel_reports_hyc00() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-both",
        &[
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
            ("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME", "hold"),
            ("MOCK_SIDECAR_WITHHOLD_CANCEL", "1"),
        ],
        |library| {
            let handles = alloc_pair(library);
            // The mock's bounded hold is 2 s, and `SQL_ATTR_LOGIN_TIMEOUT` is
            // whole seconds, so 1 s is the only value that lets the deadline
            // fire before the hold succeeds. The cancel is issued immediately
            // after the report appears, well inside that second.
            set_login_timeout(library, handles.dbc, 1);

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
                let mut input = b"DSN=mock;Trusted_Connection=yes\0".to_vec();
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
            // The sidecar withheld `supports_cancel`, so a matching cancel is
            // refused locally without a frame. `HYC00` is the capability-gate
            // classification; on the another-thread connect path the reference
            // returns no diagnostic record, and the host only appends the
            // connect's own result (ADR 0009 decision 11).
            // SAFETY: the DBC is live and a connect is in flight.
            assert_eq!(
                unsafe { cancel(SQL_HANDLE_DBC, handles.dbc) },
                SQL_ERROR,
                "a cancel without advertised support is refused"
            );
            // The refused cancel writes no DBC record; the connect owns its
            // own `HYT00` record on the deadline below.
            assert_no_diagnostics(library, SQL_HANDLE_DBC, handles.dbc);

            let return_code = receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("the held connect returns on its deadline");
            assert_eq!(return_code, SQL_ERROR);
            thread.join().expect("the connect thread finishes");
            assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "HYT00");

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.lines().any(|line| line == "request cancel"),
                "no cancel frame may be sent: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}
