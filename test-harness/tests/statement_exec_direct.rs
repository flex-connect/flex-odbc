//! SDK conformance: host-only `SQLExecDirect` behavior.
//!
//! Return codes and SQLSTATEs for null text, empty text, explicit lengths, and
//! calls before connect replay through the golden suite (`exec_direct_*`).
//! This file keeps mock-only fault injection and host input validation that a
//! SQL Server capture cannot express: zero/negative lengths, very long text,
//! the explicit-prefix `FAIL` marker, invalid handles, sidecar error
//! propagation, and transport failure.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

#[test]
fn statement_exec_direct() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- success, host-side validation, and disconnect invalidation ---
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert!(!stmt.is_null());

    let mut text = b"select 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0, SQL_NO_DATA);

    // A null StatementText pointer is HY009.
    assert_eq!(exec_direct(stmt, None, NTS), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null statement text");

    // A zero or negative TextLength other than SQL_NTS is HY090.
    assert_eq!(exec_direct(stmt, Some(text.as_mut_slice()), 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "zero text length");
    assert_eq!(exec_direct(stmt, Some(text.as_mut_slice()), -5), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative text length");

    // The explicit length is carried to the sidecar: only "SELECT 1" is sent,
    // so the FAIL marker beyond byte 8 is not seen. (The plain prefix case is
    // covered by `exec_direct_explicit_length`; the FAIL marker is mock-only.)
    let mut with_fail = b"SELECT 1 FAIL\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(with_fail.as_mut_slice()), 8),
        SQL_SUCCESS
    );
    // With SQL_NTS the sidecar sees FAIL and rejects the statement.
    assert_eq!(
        exec_direct(stmt, Some(with_fail.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "exec_direct FAIL marker");

    // TextLength is SQLINTEGER: lengths above i16::MAX are still accepted
    // (the mock ignores the SQL text).
    let mut long_statement = b"--".to_vec();
    long_statement.resize(40_000, b' ');
    long_statement.push(0);
    assert_eq!(
        exec_direct(stmt, Some(long_statement.as_mut_slice()), 40_000),
        SQL_SUCCESS
    );

    // Statement text has its own cap: one byte above the old 1 MiB string cap
    // succeeds, while a length above MAX_STATEMENT_BYTES is HY000 without
    // reading the buffer or sending a frame.
    let mut above_old_cap = vec![b' '; 1_048_577];
    assert_eq!(
        exec_direct(stmt, Some(above_old_cap.as_mut_slice()), 1_048_577),
        SQL_SUCCESS
    );
    let exec_direct_frames = || -> usize {
        config
            .reported()
            .lines()
            .filter(|line| *line == "request exec_direct")
            .count()
    };
    let before = exec_direct_frames();
    let mut tiny = [b'a'; 8];
    assert_eq!(
        exec_direct(stmt, Some(tiny.as_mut_slice()), 67_043_329),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "over-cap statement text");
    assert_eq!(exec_direct_frames(), before);

    // Null and bogus statement handles are rejected.
    assert_eq!(
        exec_direct(std::ptr::null_mut(), Some(text.as_mut_slice()), NTS),
        SQL_INVALID_HANDLE
    );
    let bogus = 0xDEAD_BEEF_usize as SQLHSTMT;
    assert_eq!(
        exec_direct(bogus, Some(text.as_mut_slice()), NTS),
        SQL_INVALID_HANDLE
    );

    // SQLDisconnect invalidates the live statement; the parent can then be
    // freed. Host-only: `disconnect_with_live_statement` is pending on
    // SQLPrepare in the replay runner.
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_INVALID_HANDLE
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- sidecar-reported execution failure ---
    config.set_mode("exec-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock execute failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut text = b"select 1\0".to_vec();
    assert_eq!(exec_direct(stmt, Some(text.as_mut_slice()), NTS), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "exec-fail");

    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after failure",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");

    config.clear_mode();
    drop(fail_state);

    // --- transport failure during exec_direct -> 08S01 --------------------
    // The mock exits after the connect response, so the first exec_direct
    // request fails on the pipe.
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut text = b"select 1\0".to_vec();
    assert_eq!(exec_direct(stmt, Some(text.as_mut_slice()), NTS), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "exec_direct after sidecar exit",
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after 08S01");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after 08S01");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after 08S01");
}

/// Connect a fresh environment to the mock, returning `(env, dbc, stmt)`.
fn connect_mock() -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    (env, dbc, stmt)
}

fn free_mock(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn exec_direct_status_no_data() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-no-data");
    let (env, dbc, stmt) = connect_mock();

    let mut text = b"update customers set name = 'x' where 1 = 0\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_NO_DATA
    );
    // SQL_NO_DATA posts no diagnostic record.
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1), (SQL_NO_DATA, None));
    // The statement is executed with no result set.
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    free_mock(env, dbc, stmt);
}

#[test]
fn exec_direct_status_success_with_info() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-success-with-info");
    let (env, dbc, stmt) = connect_mock();

    let mut text = b"select 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS_WITH_INFO
    );
    assert_eq!(
        get_diag_rec(SQL_HANDLE_STMT, stmt, 1),
        (SQL_SUCCESS, Some("01S02".to_owned()))
    );
    // The SUCCESS_WITH_INFO payload was installed exactly like SUCCESS.
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));

    free_mock(env, dbc, stmt);
}
