// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: host-local `SQLNumResultCols`.
//!
//! The captured `num_result_cols_*` scenarios replay through the golden suite.
//! This file keeps the host-defined output contract the mock can exercise
//! directly: the count comes from the IRD, a successful non-query reports 0,
//! an unexecuted or closed statement is `HY010`, a stale or disconnected
//! statement is `SQL_INVALID_HANDLE`, and a null output pointer is the
//! host-defined `SQL_ERROR`/`HY009` policy on an executed statement (the
//! state check runs first, so a never-executed statement is `HY010`).

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const NON_QUERY: &[u8] = b"create table row_count_temp (id int not null, name varchar(20) null)\0";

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
fn statement_num_result_cols() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A never-executed statement is a function-sequence error.
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "num_result_cols before execute",
    );

    // The count is the IRD record count.
    execute(stmt, TWO_COLUMN_QUERY);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));

    // A successful non-query has no result set and reports 0.
    execute(stmt, NON_QUERY);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    // Closing with no open cursor has no effect: SQLFreeStmt(SQL_CLOSE)
    // succeeds and the non-query count remains 0. SQLCloseCursor reports
    // 24000 and likewise leaves the executed state intact.
    execute(stmt, NON_QUERY);
    expect_success(
        free_stmt(stmt, SQL_CLOSE),
        "SQLFreeStmt(SQL_CLOSE) with no cursor",
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    execute(stmt, NON_QUERY);
    assert_eq!(close_cursor(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "SQLCloseCursor with no cursor",
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    // A failed execute leaves the statement unexecuted.
    let mut failing = b"select * from missing_table /* FAIL */\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(failing.as_mut_slice()), NTS),
        SQL_ERROR
    );
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "num_result_cols after failed execute",
    );

    // SQLCloseCursor discards the result metadata.
    execute(stmt, CUSTOMER_QUERY);
    expect_success(close_cursor(stmt), "SQLCloseCursor");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "num_result_cols after close cursor",
    );

    // SQLFreeStmt(SQL_CLOSE) behaves like SQLCloseCursor for metadata.
    execute(stmt, CUSTOMER_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "num_result_cols after free_stmt close",
    );

    // A null ColumnCountPtr is host-defined `SQL_ERROR`/`HY009` on an executed
    // statement (the reference is silent; the DM capture's SQL_SUCCESS is a
    // documented deviation). The state check precedes the argument check: a
    // never-executed statement with a null pointer is `HY010`.
    let (fresh_return, fresh) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(fresh_return, SQL_SUCCESS);
    // SAFETY: the statement is live and the driver must not write through the
    // null pointer.
    assert_eq!(
        unsafe { SQLNumResultCols(fresh, std::ptr::null_mut()) },
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        fresh,
        "HY010",
        "num_result_cols null output before execute",
    );
    expect_success(
        free_handle(SQL_HANDLE_STMT, fresh),
        "free the fresh statement",
    );

    execute(stmt, CUSTOMER_QUERY);
    // SAFETY: the statement is live and the driver must not write through the
    // null pointer.
    assert_eq!(
        unsafe { SQLNumResultCols(stmt, std::ptr::null_mut()) },
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "num_result_cols null output after execute",
    );

    // A stale handle is invalid, as is a live statement after SQLDisconnect.
    let (stale_return, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stale_return, SQL_SUCCESS);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stale),
        "free the stale statement",
    );
    assert_eq!(num_result_cols(stale).0, SQL_INVALID_HANDLE);

    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(num_result_cols(stmt).0, SQL_INVALID_HANDLE);

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}
