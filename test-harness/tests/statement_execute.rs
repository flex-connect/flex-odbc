//! SDK conformance: host-defined `SQLExecute` behavior.
//!
//! The captured execute scenarios replay through the golden suite. This file
//! keeps the contract the mock can exercise directly: the prepared and open
//! cursor gates, re-execution after both close paths, the prepared IRD restore,
//! the execute-time row count (including the prepared non-query 0), fetch and
//! `SQLGetData` through a prepared execute, replacement by `SQLExecDirect`,
//! invalid handles, and sidecar/transport failure mapping.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const EMPTY_RESULT_QUERY: &[u8] = b"select customer_id from customers where 1 = 0\0";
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

fn prepare_text(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    prepare(stmt, Some(text.as_mut_slice()), NTS)
}

fn exec_direct_text(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn expect_sqlstate(stmt: SQLHSTMT, state: &str, context: &str) {
    let (return_code, actual) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{context}: no diagnostic record"
    );
    assert_eq!(actual.as_deref(), Some(state), "{context}");
}

fn assert_prepared_metadata(stmt: SQLHSTMT, context: &str) {
    assert_eq!(
        num_result_cols(stmt),
        (SQL_SUCCESS, 2),
        "{context}: prepared IRD count"
    );
    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 2, 256, false);
    assert_eq!(return_code, SQL_SUCCESS, "{context}: describe col");
    assert_eq!(name.as_deref(), Some("name"), "{context}: column name");
    assert_eq!(name_length, 4, "{context}: name length");
    assert_eq!(data_type, -9, "{context}: concise type");
    assert_eq!(column_size, 64, "{context}: column size");
    assert_eq!(decimal_digits, 0, "{context}: decimal digits");
    assert_eq!(nullable, SQL_NO_NULLS, "{context}: nullability");
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE),
        (SQL_SUCCESS, 4),
        "{context}: SQL_DESC_CONCISE_TYPE"
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_COUNT),
        (SQL_SUCCESS, 2),
        "{context}: SQL_DESC_COUNT"
    );
}

#[test]
fn statement_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- sequencing, re-execution, metadata, and row count -----------------
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A never-prepared statement is a function-sequence error; null and bogus
    // handles are invalid without a diagnostic.
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "execute before prepare");
    assert_eq!(execute(std::ptr::null_mut()), SQL_INVALID_HANDLE);
    let bogus = 0xDEAD_BEEF_usize as SQLHSTMT;
    assert_eq!(execute(bogus), SQL_INVALID_HANDLE);

    // A prepared SELECT executes and installs its IRD and first page.
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));

    // A second execute without closing the cursor is 24000, fetched or not.
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "24000", "second execute on an unfetched cursor");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Closing returns the statement to the prepared state: the prepared IRD
    // is back and SQLRowCount is a sequence error.
    assert_prepared_metadata(stmt, "after SQLCloseCursor");
    assert_eq!(row_count(stmt).0, SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "row count after close");

    // The prepared SELECT is re-executable, and a fetched cursor blocks the
    // next execute just like an unfetched one.
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "24000", "second execute after fetch");

    // SQLFreeStmt(SQL_CLOSE) also restores the prepared state and re-executes.
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_prepared_metadata(stmt, "after SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(execute(stmt), SQL_SUCCESS);

    // Fetch and SQLGetData work through a prepared execute.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (get_data_return, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        get_data_return, SQL_SUCCESS,
        "get data through prepared execute"
    );
    assert_eq!(indicator, 1);
    assert_eq!(bytes.first(), Some(&b'1'));

    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A non-empty SELECT reports -1; an empty initial result page reports 0.
    assert_eq!(prepare_text(stmt, CUSTOMER_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(prepare_text(stmt, EMPTY_RESULT_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A prepared non-query has no cursor, so it executes twice and reports the
    // captured 0 (the direct path reports -1).
    assert_eq!(prepare_text(stmt, NON_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));

    // SQLExecDirect after a prepare replaces it; the following execute is
    // HY010 and its open cursor gates a new prepare.
    assert_eq!(exec_direct_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "execute after exec-direct");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQLDisconnect invalidates the live statement handle (ADR 0045 D1).
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(execute(stmt), SQL_INVALID_HANDLE);

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- sidecar-reported execute failure ----------------------------------
    config.set_mode("execute-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock execute failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, NON_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "HYT00", "execute-fail");

    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after failure",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");

    config.clear_mode();
    drop(fail_state);

    // --- sidecar-reported NO_DATA execute ----------------------------------
    // A NO_DATA reply is not an install success: it is SQL_NO_DATA with no
    // diagnostic, the prepared state is retained, and the statement is marked
    // executed with the prepared non-query row count (0) and no result set.
    config.set_mode("execute-no-data");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, NON_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_NO_DATA);
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1), (SQL_NO_DATA, None));
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));
    // The prepared state is retained, so the statement can execute again.
    assert_eq!(execute(stmt), SQL_NO_DATA);

    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after NO_DATA",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after NO_DATA");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after NO_DATA");

    // --- transport failure during execute -> 08S01 -------------------------
    // The mock exits after the prepare reply, so the execute request fails on
    // the pipe and the host shuts the environment down.
    config.set_mode("die-after-prepare");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "08S01", "execute after sidecar exit");
    assert!(
        process_exited(pid),
        "a transport failure during execute must leave the sidecar exited"
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after 08S01");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after 08S01");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after 08S01");
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes pass the
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

/// A rejected static page must not install its columns: the statement stays
/// prepared, so `SQLNumResultCols` reports the prepare-time count.
#[test]
fn a_rejected_static_page_leaves_the_prepared_ird_in_place() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("execute-malformed-static-page");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // The cursor type is set before the prepare: on a prepared statement it is
    // HY011.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    let (prepared_return, prepared_count) = num_result_cols(stmt);
    assert_eq!(
        (prepared_return, prepared_count),
        (SQL_SUCCESS, 2),
        "the prepare-time IRD count"
    );

    assert_eq!(
        execute(stmt),
        SQL_ERROR,
        "the malformed static page is rejected"
    );
    expect_sqlstate(stmt, "HY000", "malformed static page");

    let (count_return, count) = num_result_cols(stmt);
    assert!(
        (count_return == SQL_SUCCESS && count == prepared_count) || count_return == SQL_ERROR,
        "a failed execute must not leave the rejected result's columns in the IRD: got ({count_return}, {count})"
    );
    if count_return == SQL_ERROR {
        expect_sqlstate(stmt, "HY010", "num result cols after a failed execute");
    }

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
