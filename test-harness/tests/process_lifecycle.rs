//! SDK conformance tests for environment, connection, and sidecar process
//! lifecycle.
//!
//! Single-connection return codes and SQLSTATEs are covered by the golden
//! replay. This file owns what a SQL Server capture cannot express: multiple
//! connections sharing one sidecar process, the mock report/pid evidence, fault
//! injection, and the ODBC 2.x wrappers. Statement-handle lifecycle is covered
//! by the `statement_*` modules and the golden replay.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

#[test]
fn process_lifecycle() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // The full lifecycle, including the mock's report and pid files.
    run_ok_path(
        &LibraryDriver::default(),
        &config,
        Expectations {
            report: true,
            pidfile: true,
            mock: true,
        },
    );

    // --- Sidecar-reported connection failure --------------------------
    config.set_mode("fail");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        return_code, SQL_ERROR,
        "expected the mock failure to surface"
    );

    let text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(text.starts_with("HY000:"), "unexpected diagnostics: {text}");
    assert!(text.contains("mock"), "unexpected message: {text}");
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 2).0, SQL_NO_DATA);
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 0).0, SQL_ERROR);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");
    assert!(process_exited(pid), "the failed sidecar did not exit");
    config.clear_mode();

    // --- ODBC 2.x compatibility wrappers ------------------------------
    let env = back_compat::alloc_env();
    let dbc = back_compat::alloc_connect(env);
    expect_success(back_compat::free_connect(dbc), "SQLFreeConnect");
    expect_success(back_compat::free_env(env), "SQLFreeEnv");
}
