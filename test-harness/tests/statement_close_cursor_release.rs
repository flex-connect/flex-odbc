//! SDK conformance: `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` release the
//! sidecar cursor state (ADR 0045 D17).
//!
//! The SQL Server capture observes the slot release through a second
//! statement's execute; the wire message itself is asserted here through the
//! mock sidecar's report file. The no-cursor paths stay host-local and send
//! nothing.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

const SELECT: &[u8] = b"select customer_id from customers order by customer_id\0";

/// Connect one environment to the mock and return its DBC.
fn connected() -> (SQLHENV, SQLHDBC) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
    (env, dbc)
}

fn alloc_stmt(dbc: SQLHDBC) -> SQLHSTMT {
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(allocated, "alloc STMT");
    assert!(
        !stmt.is_null(),
        "SQLAllocHandle(STMT) returned a null handle"
    );
    stmt
}

fn exec(stmt: SQLHSTMT, what: &str) -> SQLRETURN {
    let mut text = SELECT.to_vec();
    let return_code = exec_direct(stmt, Some(&mut text), -3);
    expect_success(return_code, what);
    return_code
}

fn free_cursor_lines(report: &str) -> Vec<&str> {
    report
        .lines()
        .filter(|line| line.starts_with("free_cursor "))
        .collect()
}

#[test]
fn close_cursor_releases_the_mock_slot_for_a_second_statement() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc) = connected();

    let first = alloc_stmt(dbc);
    exec(first, "exec first");
    let second = alloc_stmt(dbc);
    assert_eq!(
        exec_direct(second, Some(&mut SELECT.to_vec()), -3),
        SQL_ERROR,
        "the second statement is busy while the first has results pending"
    );

    expect_success(close_cursor(first), "SQLCloseCursor");

    exec(second, "exec second after close");

    let reported = config.reported();
    let lines = free_cursor_lines(&reported);
    assert_eq!(
        lines.len(),
        1,
        "SQLCloseCursor should send one free_cursor: {reported:?}"
    );
    let mut fields = lines[0].split_whitespace();
    assert_eq!(fields.next(), Some("free_cursor"));
    let connection_id: u64 = fields.next().expect("connection id").parse().expect("id");
    let statement_id: u64 = fields.next().expect("statement id").parse().expect("id");
    assert!(
        connection_id > 0,
        "connection id should be nonzero: {reported:?}"
    );
    assert!(
        statement_id > 0,
        "statement id should be nonzero: {reported:?}"
    );
    assert!(fields.next().is_none(), "unexpected trailing fields");

    expect_success(free_handle(SQL_HANDLE_STMT, first), "free first");
    expect_success(free_handle(SQL_HANDLE_STMT, second), "free second");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn free_stmt_close_releases_the_mock_slot_for_a_second_statement() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc) = connected();

    let first = alloc_stmt(dbc);
    exec(first, "exec first");
    let second = alloc_stmt(dbc);
    assert_eq!(
        exec_direct(second, Some(&mut SELECT.to_vec()), -3),
        SQL_ERROR,
        "the second statement is busy while the first has results pending"
    );

    expect_success(free_stmt(first, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");

    exec(second, "exec second after close");

    let reported = config.reported();
    assert_eq!(
        free_cursor_lines(&reported).len(),
        1,
        "SQLFreeStmt(SQL_CLOSE) should send one free_cursor: {reported:?}"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, first), "free first");
    expect_success(free_handle(SQL_HANDLE_STMT, second), "free second");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn no_cursor_paths_send_no_free_cursor() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc) = connected();

    let stmt = alloc_stmt(dbc);

    // No cursor was ever opened: SQLCloseCursor is 24000 and SQLFreeStmt
    // (SQL_CLOSE) succeeds; neither sends a request.
    assert_eq!(
        close_cursor(stmt),
        SQL_ERROR,
        "SQLCloseCursor without a cursor should be SQL_ERROR"
    );
    expect_success(
        free_stmt(stmt, SQL_CLOSE),
        "SQLFreeStmt(SQL_CLOSE) without a cursor",
    );

    // After a real close, a second close and another SQL_CLOSE send nothing.
    exec(stmt, "exec");
    expect_success(close_cursor(stmt), "first close");
    assert_eq!(close_cursor(stmt), SQL_ERROR, "second close is 24000");
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQL_CLOSE after close");

    let reported = config.reported();
    assert_eq!(
        free_cursor_lines(&reported).len(),
        1,
        "only the close with an open cursor should send free_cursor: {reported:?}"
    );
    assert_eq!(
        reported
            .lines()
            .filter(|line| *line == "request free_cursor")
            .count(),
        1,
        "no-cursor paths must not send a free_cursor frame: {reported:?}"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn a_failed_free_cursor_keeps_the_cursor_open_and_the_slot_busy() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("free-cursor-fail");

    let (env, dbc) = connected();
    let first = alloc_stmt(dbc);
    exec(first, "exec first");
    let second = alloc_stmt(dbc);
    assert_eq!(
        exec_direct(second, Some(&mut SELECT.to_vec()), -3),
        SQL_ERROR,
        "the second statement is busy"
    );

    assert_eq!(
        close_cursor(first),
        SQL_ERROR,
        "a sidecar release failure should be SQL_ERROR"
    );
    // The buffered cursor is still open, so a fetch still returns its row.
    expect_success(fetch(first), "fetch after failed close");
    // The statement still holds the slot.
    assert_eq!(
        exec_direct(second, Some(&mut SELECT.to_vec()), -3),
        SQL_ERROR,
        "a failed close must leave the slot busy"
    );

    let reported = config.reported();
    assert_eq!(
        free_cursor_lines(&reported).len(),
        1,
        "the failed close still sends the request: {reported:?}"
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, first), "free first");
    expect_success(free_handle(SQL_HANDLE_STMT, second), "free second");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn close_keeps_a_prepared_statement_re_executable() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc) = connected();

    let stmt = alloc_stmt(dbc);
    let mut text = SELECT.to_vec();
    expect_success(prepare(stmt, Some(&mut text), -3), "prepare");
    expect_success(execute(stmt), "execute prepared");

    // The prepared text survives both close forms, and the statement remains
    // re-executable.
    expect_success(close_cursor(stmt), "close prepared cursor");
    expect_success(execute(stmt), "re-execute after SQLCloseCursor");
    expect_success(free_stmt(stmt, SQL_CLOSE), "close prepared cursor again");
    expect_success(execute(stmt), "re-execute after SQLFreeStmt(SQL_CLOSE)");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
