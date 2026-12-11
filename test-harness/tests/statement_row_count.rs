//! SDK conformance: host-local `SQLRowCount`.
//!
//! The captured `row_count_*` scenarios replay through the golden suite. This
//! file keeps the host-defined output contract the mock can exercise directly:
//! a non-empty SELECT and a successful non-query report `-1`, an empty initial
//! result page reports `0`, an unexecuted or closed statement is `HY010`, a
//! stale or disconnected statement is `SQL_INVALID_HANDLE`, the count is fixed
//! at execute time across fetches, and a null output pointer is not
//! dereferenced.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// Two host pages (`PAGE_SIZE` is 100) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 100 + 1;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const EMPTY_QUERY: &[u8] = b"select customer_id from customers where 1 = 0\0";
const NON_QUERY: &[u8] = b"set nocount on\0";
const UPDATED_ROWS: &[u8] = b"update customers set name = name where customer_id <= 2\0";
const INSERT_ONE: &[u8] = b"insert into #row_count_temp (id, name) values (1, 'a')\0";
const DELETE_TWO: &[u8] = b"delete from #row_count_temp where id <= 2\0";
const ZERO_ROW_UPDATE: &[u8] = b"update #row_count_temp set name = name where id = 99\0";
const ZERO_ROW_DELETE: &[u8] = b"delete from #row_count_temp where id = 99\0";
const CREATE_TEMP: &[u8] =
    b"create table #row_count_temp (id int not null, name varchar(20) null)\0";

fn exec_direct_bytes(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn prepare_bytes(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    prepare(stmt, Some(text.as_mut_slice()), NTS)
}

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

fn expect_hy010(stmt: SQLHSTMT, context: &str) {
    assert_eq!(row_count(stmt).0, SQL_ERROR, "{context}");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", context);
}

#[test]
fn statement_row_count() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A never-executed statement is a function-sequence error.
    expect_hy010(stmt, "row_count before execute");

    // A non-empty SELECT reports "not available", and fetching to the end does
    // not change the count cached at execute time.
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    let mut fetched = 0;
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                fetched += 1;
                assert!(
                    fetched <= MAX_FETCH_ROWS,
                    "SQLFetch returned more than {MAX_FETCH_ROWS} rows without SQL_NO_DATA"
                );
            }
            SQL_NO_DATA => break,
            other => panic!("fetch returned {other}"),
        }
    }
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));

    // A zero-row SELECT reports 0.
    execute(stmt, EMPTY_QUERY);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));

    // A successful non-query reports -1.
    execute(stmt, NON_QUERY);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));

    // A failed execute leaves the statement unexecuted.
    let mut failing = b"select * from missing_table /* FAIL */\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(failing.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_hy010(stmt, "row_count after failed execute");

    // SQLCloseCursor discards the result state.
    execute(stmt, CUSTOMER_QUERY);
    expect_success(close_cursor(stmt), "SQLCloseCursor");
    expect_hy010(stmt, "row_count after close cursor");

    // SQLFreeStmt(SQL_CLOSE) behaves like SQLCloseCursor.
    execute(stmt, CUSTOMER_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    expect_hy010(stmt, "row_count after free_stmt close");

    // A null output pointer is not dereferenced; the executed statement
    // succeeds. The capture is Driver-Manager/undefined and never replayed.
    execute(stmt, CUSTOMER_QUERY);
    // SAFETY: the statement is live and the driver must not write through the
    // null pointer.
    assert_eq!(
        unsafe { SQLRowCount(stmt, std::ptr::null_mut()) },
        SQL_SUCCESS
    );

    // A stale handle is invalid, as is a live statement after SQLDisconnect.
    let (stale_return, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stale_return, SQL_SUCCESS);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stale),
        "free the stale statement",
    );
    assert_eq!(row_count(stale).0, SQL_INVALID_HANDLE);

    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(row_count(stmt).0, SQL_INVALID_HANDLE);

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}

#[test]
fn statement_row_count_searched_dml() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A searched UPDATE/INSERT/DELETE caches its affected-row count.
    assert_eq!(exec_direct_bytes(stmt, UPDATED_ROWS), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 2));
    assert_eq!(exec_direct_bytes(stmt, INSERT_ONE), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(exec_direct_bytes(stmt, DELETE_TWO), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 2));

    // A zero-row DML is SQL_NO_DATA with no diagnostic, and the count is 0.
    assert_eq!(exec_direct_bytes(stmt, ZERO_ROW_UPDATE), SQL_NO_DATA);
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).starts_with("no diagnostic record"),
        "SQL_NO_DATA posts no diagnostic"
    );
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(exec_direct_bytes(stmt, ZERO_ROW_DELETE), SQL_NO_DATA);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));

    // SQLExecute caches the prepared searched-DML count too.
    assert_eq!(prepare_bytes(stmt, UPDATED_ROWS), SQL_SUCCESS);
    assert_eq!(flex_odbc_test_harness::execute(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 2));

    // SET NOCOUNT ON is connection-scoped: the DML succeeds without a count.
    let nocount_dbc = alloc_connect(env);
    connect(nocount_dbc);
    let (_, nocount_stmt) = alloc_handle(SQL_HANDLE_STMT, nocount_dbc);
    assert_eq!(exec_direct_bytes(nocount_stmt, NON_QUERY), SQL_SUCCESS);
    assert_eq!(exec_direct_bytes(nocount_stmt, UPDATED_ROWS), SQL_SUCCESS);
    assert_eq!(row_count(nocount_stmt), (SQL_SUCCESS, -1));

    // The prepared form also caches -1: the reply marks the suppressed count
    // as unavailable instead of relying on the prepared non-query fallback.
    assert_eq!(prepare_bytes(nocount_stmt, UPDATED_ROWS), SQL_SUCCESS);
    assert_eq!(flex_odbc_test_harness::execute(nocount_stmt), SQL_SUCCESS);
    assert_eq!(row_count(nocount_stmt), (SQL_SUCCESS, -1));

    // A DDL non-query's count does not apply, so it keeps the page-based
    // fallback: -1 when executed directly and 0 when prepared.
    assert_eq!(exec_direct_bytes(nocount_stmt, CREATE_TEMP), SQL_SUCCESS);
    assert_eq!(row_count(nocount_stmt), (SQL_SUCCESS, -1));
    assert_eq!(prepare_bytes(nocount_stmt, CREATE_TEMP), SQL_SUCCESS);
    assert_eq!(flex_odbc_test_harness::execute(nocount_stmt), SQL_SUCCESS);
    assert_eq!(row_count(nocount_stmt), (SQL_SUCCESS, 0));

    expect_success(disconnect(dbc), "SQLDisconnect");
    expect_success(disconnect(nocount_dbc), "SQLDisconnect (nocount)");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(
        free_handle(SQL_HANDLE_DBC, nocount_dbc),
        "free DBC (nocount)",
    );
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn statement_row_count_success_with_info_dml_caches_affected_rows() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-success-with-info-affected");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // The warning is posted normally and the affected count is still cached.
    assert_eq!(exec_direct_bytes(stmt, UPDATED_ROWS), SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "SUCCESS_WITH_INFO DML");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 2));

    expect_success(disconnect(dbc), "SQLDisconnect");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn statement_row_count_rejects_affected_rows_above_sqllen() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-affected-rows-overflow");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // An affected-row count that does not fit SQLLEN is a malformed reply.
    assert_eq!(exec_direct_bytes(stmt, UPDATED_ROWS), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "affected-row overflow");
    expect_hy010(stmt, "row_count after an over-range affected-row count");

    expect_success(disconnect(dbc), "SQLDisconnect");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
