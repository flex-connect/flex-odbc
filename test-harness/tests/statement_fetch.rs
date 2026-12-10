//! SDK conformance: host-only `SQLFetch` behavior.
//!
//! The golden replay covers fetching a result set to its end, fetching before
//! execute, and empty result sets (`fetch_until_end`,
//! `fetch_before_exec_direct`, `fetch_empty_result_set`). This file keeps the
//! two cases a SQL Server capture cannot express: the `FetchRequest` path
//! (`fetch-batches` mode) and statement invalidation after a disconnect.

use flex_odbc::odbc::convert::types::SQL_C_CHAR;
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NORMAL_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NO_RESULT_QUERY: &[u8] = b"set nocount on\0";

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn execute(stmt: SQLHSTMT, query: &[u8]) {
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
}

#[test]
fn statement_fetch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- SQLDisconnect invalidates the live statement handle --------------
    // `disconnect_with_live_statement` is not replayable (it uses SQLPrepare,
    // which the replay runner does not map yet), so this stays host-only.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(fetch(stmt), SQL_INVALID_HANDLE);
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- has_more crosses the FetchRequest path ---------------------------
    // Mock-only: the capture runner sees one page per execute, not the host's
    // second request for continuation rows.
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);

    // The first row is buffered by exec_direct; the remaining rows arrive
    // through a fetch request, and the cursor still ends after six rows.
    for _ in 0..6 {
        assert_eq!(fetch(stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // --- A block rowset spans the FetchRequest page boundary ---------------
    // `fetch-batches` returns one row, then the remaining rows from the next
    // fetch request. A rowset of three therefore spans both pages.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    // SAFETY: the statement is live and integer/pointer attributes pass their
    // value in ValuePtr.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
    }
    let mut statuses = [0xFFFFu16; 3];
    let mut fetched: SQLULEN = 99;
    // SAFETY: the buffers outlive the fetches.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                statuses.as_mut_ptr().cast(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            SQLSetStmtAttr(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                std::ptr::addr_of_mut!(fetched).cast(),
                0,
            ),
            SQL_SUCCESS
        );
    }
    execute(stmt, NORMAL_QUERY);
    statuses = [0xFFFF; 3];
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
    statuses = [0xFFFF; 3];
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetched, 0);

    // --- SQLGetData is HY109 while a block rowset is positioned -------------
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "block rowset get_data");
    // SAFETY: the statement is live and the size is passed by value.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
    }
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // --- MAX_ROWS caps the rowset across the page boundary -----------------
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    // SAFETY: the statement is live and the values are passed by value.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_MAX_ROWS, 5 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
    }
    execute(stmt, NORMAL_QUERY);
    statuses = [0xFFFF; 3];
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
    statuses = [0xFFFF; 3];
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        (fetched, statuses),
        (2, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_NOROW])
    );
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetched, 0);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    config.clear_mode();
}

/// `SQLFetch` distinguishes a never-executed statement (HY010) from an executed
/// statement without a result set (24000), and a re-execute or a cursor reset
/// replaces the state.
#[test]
fn statement_fetch_cursor_state_without_a_result_set() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Never executed.
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch before execute");

    // Prepared but not executed.
    let mut prepared = NORMAL_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch after prepare");

    // A successful non-query leaves the statement executed with no result set.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "fetch after non-query");

    // A later SELECT execute replaces the non-query state.
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // SQLFreeStmt(SQL_CLOSE) with no cursor open has no effect: the executed
    // non-query state survives, so the next fetch is still 24000.
    execute(stmt, NO_RESULT_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "free_stmt SQL_CLOSE");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "fetch after closing a non-query",
    );

    // SQLCloseCursor with no cursor open stays 24000, even after a non-query.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(close_cursor(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "close cursor on a non-query",
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
