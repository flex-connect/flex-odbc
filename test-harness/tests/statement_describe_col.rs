//! SDK conformance: host-local `SQLDescribeCol`.
//!
//! The captured `describe_col_*` scenarios replay through the golden suite.
//! This file keeps the host-defined output contract the mock can exercise
//! directly: the values come from the IRD, truncation reports `01004` with the
//! full name length, a null name buffer only reports the length, bookmarks and
//! out-of-range columns are `07009`, an unexecuted or closed statement is
//! `HY010`, a successful non-query is `07005`, a negative buffer is `HY090`, a
//! stale or disconnected statement is `SQL_INVALID_HANDLE`, and null output
//! pointers are not dereferenced.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const NON_QUERY: &[u8] = b"set nocount on\0";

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
fn statement_describe_col() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A never-executed statement is a function-sequence error.
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe_col before execute",
    );

    // The IRD is the metadata source.
    execute(stmt, TWO_COLUMN_QUERY);
    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 1, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("customer_id"));
    assert_eq!(name_length, 11);
    assert_eq!(data_type, 4);
    assert_eq!(column_size, 10);
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, 0);

    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 2, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("name"));
    assert_eq!(name_length, 4);
    assert_eq!(data_type, -9);
    assert_eq!(column_size, 64);
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, 0);

    // A three-byte buffer truncates to "na" but reports the full length.
    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 2, 3, false);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(name.as_deref(), Some("na"));
    assert_eq!(name_length, 4);
    assert_eq!(
        (data_type, column_size, decimal_digits, nullable),
        (-9, 64, 0, 0)
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "describe_col truncated");

    // A null name buffer writes no name but still reports the full length.
    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 2, 256, true);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name, None);
    assert_eq!(name_length, 4);
    assert_eq!(
        (data_type, column_size, decimal_digits, nullable),
        (-9, 64, 0, 0)
    );

    // Column 0 (bookmarks off) and a column past the end are invalid indexes.
    assert_eq!(describe_col(stmt, 0, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "describe_col bookmark 0");
    assert_eq!(describe_col(stmt, 3, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "describe_col out of range");

    // A negative buffer length is rejected.
    assert_eq!(describe_col(stmt, 1, -1, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "describe_col negative buffer",
    );

    // Null output pointers are not dereferenced. The reference leaves them
    // undefined; the host guards every one and still succeeds.
    let null_outputs = unsafe {
        SQLDescribeCol(
            stmt,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(null_outputs, SQL_SUCCESS);

    // A successful non-query has no result set: 07005 before the index check.
    execute(stmt, NON_QUERY);
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07005",
        "describe_col after non-query",
    );

    // SQLCloseCursor discards the result metadata.
    execute(stmt, TWO_COLUMN_QUERY);
    expect_success(close_cursor(stmt), "SQLCloseCursor");
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe_col after close cursor",
    );

    // SQLFreeStmt(SQL_CLOSE) behaves like SQLCloseCursor for metadata.
    execute(stmt, TWO_COLUMN_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe_col after free_stmt close",
    );

    // A stale handle is invalid, as is a live statement after SQLDisconnect.
    let (stale_return, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stale_return, SQL_SUCCESS);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stale),
        "free the stale statement",
    );
    assert_eq!(describe_col(stale, 1, 256, false).0, SQL_INVALID_HANDLE);

    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_INVALID_HANDLE);

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}
