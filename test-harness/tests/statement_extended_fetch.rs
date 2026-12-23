//! SDK conformance: `SQLExtendedFetch` row diagnostics (ADR 0010 decision 7).
//!
//! The golden replay covers the captured outcomes, but a SQL Server capture
//! cannot express the diagnostic ordering this entrypoint defines: a warning
//! row opens its diagnostic group with `01S01` (Error in row), a failed row
//! puts its error record before `01S01`, and a per-row warning is
//! `SQL_ROW_SUCCESS` in the status array while an all-error rowset is
//! `SQL_SUCCESS_WITH_INFO`.

#![allow(clippy::too_many_lines)]

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG, SQL_C_TYPE_DATE};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const NULL_QUERY: &[u8] =
    b"select cast(null as int) as nullable_value from customers order by customer_id\0";
const MANY_QUERY: &[u8] = b"select n from many_rows\0";
const WIDE_ROW_QUERY: &[u8] = b"select c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12, c13, c14, c15, c16, c17, c18, c19, c20 from wide_row\0";
const CUSTOMER_ID_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";

const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;
const SQL_NO_COLUMN_NUMBER: SQLINTEGER = -1;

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

fn set_rowset_size(stmt: SQLHSTMT, size: usize) {
    // SAFETY: integer statement attributes are passed by value in ValuePtr.
    let return_code = unsafe { SQLSetStmtAttr(stmt, SQL_ROWSET_SIZE, size as SQLPOINTER, 0) };
    assert_eq!(return_code, SQL_SUCCESS);
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, value: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, 0) }
}

fn bind(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target: *mut c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the
    // binding is in effect and sizes them for the C target.
    unsafe { SQLBindCol(stmt, column, target_type, target, buffer_length, indicator) }
}

fn extended_fetch(
    stmt: SQLHSTMT,
    row_count: &mut SQLULEN,
    status: &mut [SQLUSMALLINT],
) -> SQLRETURN {
    // SAFETY: the statement handle is live and both output buffers are sized
    // by the caller to the current rowset size.
    unsafe {
        SQLExtendedFetch(
            stmt,
            SQL_FETCH_NEXT as SQLUSMALLINT,
            0,
            row_count,
            status.as_mut_ptr(),
        )
    }
}

/// Every diagnostic SQLSTATE on the handle, in record order.
fn sql_states(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> Vec<String> {
    let (_, count) = get_diag_field(handle_type, handle);
    let count = SQLSMALLINT::try_from(count.max(0)).unwrap_or(SQLSMALLINT::MAX);
    let mut states = Vec::new();
    for record in 1..=count {
        let (return_code, state) = get_diag_rec(handle_type, handle, record);
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            break;
        }
        states.push(state.unwrap_or_default());
    }
    states
}

/// `SQLGetDiagField` for an integer field; `BufferLength` is ignored.
fn diag_integer<T>(stmt: SQLHSTMT, record: SQLSMALLINT, identifier: SQLSMALLINT) -> (SQLRETURN, T)
where
    T: Default,
{
    let mut value = T::default();
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the handle is live and the output cell matches the field's type.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            record,
            identifier,
            (&mut value as *mut T).cast(),
            0,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_row_numbers(stmt: SQLHSTMT, count: usize) -> Vec<SQLLEN> {
    let count = count as SQLSMALLINT;
    (1..=count)
        .map(|record| {
            let (return_code, row) = diag_integer::<SQLLEN>(stmt, record, SQL_DIAG_ROW_NUMBER);
            assert_eq!(return_code, SQL_SUCCESS);
            row
        })
        .collect()
}

fn diag_column_numbers(stmt: SQLHSTMT, count: usize) -> Vec<SQLINTEGER> {
    let count = count as SQLSMALLINT;
    (1..=count)
        .map(|record| {
            let (return_code, column) =
                diag_integer::<SQLINTEGER>(stmt, record, SQL_DIAG_COLUMN_NUMBER);
            assert_eq!(return_code, SQL_SUCCESS);
            column
        })
        .collect()
}

fn assert_all_columns_are_unassociated(stmt: SQLHSTMT, count: usize) {
    assert!(
        diag_column_numbers(stmt, count)
            .iter()
            .all(|&column| column == SQL_NO_COLUMN_NUMBER),
        "fetch records have no column association"
    );
}

/// Bind column 1 as a `SQL_C_TYPE_DATE` target over rowset 20, so every
/// integer row's conversion is `07006`.
fn bind_date_rowset(stmt: SQLHSTMT, dates: &mut [u8], indicators: &mut [SQLLEN]) {
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_TYPE_DATE,
            dates.as_mut_ptr().cast(),
            0,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
}

#[test]
fn extended_fetch_warning_group_starts_with_01s01() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, NAME_QUERY);
    set_rowset_size(stmt, 2);
    // A four-byte character target truncates "Alice" (six bytes with the
    // terminator) and fits "Bob".
    let mut data = [0u8; 8];
    let mut indicators = [0isize; 2];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            4,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );

    let mut row_count: SQLULEN = 0;
    let mut status = [0u16; 2];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 2);
    // A per-row warning still marks the row as successfully fetched.
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    // The indicator is the untruncated converted length ("Alice", "Bob").
    assert_eq!(indicators, [5, 3]);
    // The warning row's group opens with `01S01`, then the conversion warning,
    // both carrying rowset element 1.
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), ["01S01", "01004"]);
    assert_eq!(diag_row_numbers(stmt, 2), [1, 1]);
    assert_all_columns_are_unassociated(stmt, 2);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn extended_fetch_row_error_record_precedes_01s01() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, NULL_QUERY);
    set_rowset_size(stmt, 2);
    // NULL data with no indicator is `22002` and fails the row.
    let mut data = [0i32; 2];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );

    let mut row_count: SQLULEN = 0;
    let mut status = [0u16; 2];
    // Every row failed, but `SQLExtendedFetch` reports the row-level errors as
    // a warning so the rowset is still delivered (ADR 0010 decision 7).
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 2);
    assert_eq!(status, [SQL_ROW_ERROR, SQL_ROW_ERROR]);
    // Each failed row's error record precedes its `01S01` group marker, and the
    // sink's row-number ordering keeps each row's group together.
    assert_eq!(
        sql_states(SQL_HANDLE_STMT, stmt),
        ["22002", "01S01", "22002", "01S01"]
    );
    assert_eq!(diag_row_numbers(stmt, 4), [1, 1, 2, 2]);
    assert_all_columns_are_unassociated(stmt, 4);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn extended_fetch_large_rowset_groups_retained() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, MANY_QUERY);
    set_rowset_size(stmt, 20);
    let mut dates = [0u8; 20 * 6];
    let mut indicators = [0isize; 20];
    bind_date_rowset(stmt, &mut dates, &mut indicators);

    let mut row_count: SQLULEN = 0;
    let mut status = [SQL_ROW_NOROW; 20];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 20);
    assert_eq!(status, [SQL_ROW_ERROR; 20]);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 40);
    let expected_states: Vec<String> = (1..=20)
        .flat_map(|_| ["07006".to_owned(), "01S01".to_owned()])
        .collect();
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), expected_states);
    let expected_rows: Vec<SQLLEN> = (1..=20).flat_map(|row| [row, row]).collect();
    assert_eq!(diag_row_numbers(stmt, 40), expected_rows);
    assert_all_columns_are_unassociated(stmt, 40);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn extended_fetch_second_rowset_restarts_row_numbers() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, MANY_QUERY);
    set_rowset_size(stmt, 20);
    let mut dates = [0u8; 20 * 6];
    let mut indicators = [0isize; 20];
    bind_date_rowset(stmt, &mut dates, &mut indicators);

    let mut row_count: SQLULEN = 0;
    let mut status = [SQL_ROW_NOROW; 20];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "first rowset diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 20);

    row_count = 0;
    status = [SQL_ROW_NOROW; 20];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "second rowset diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 20);
    assert_eq!(status, [SQL_ROW_ERROR; 20]);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 40);
    let expected_states: Vec<String> = (1..=20)
        .flat_map(|_| ["07006".to_owned(), "01S01".to_owned()])
        .collect();
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), expected_states);
    let expected_rows: Vec<SQLLEN> = (1..=20).flat_map(|row| [row, row]).collect();
    assert_eq!(
        diag_row_numbers(stmt, 40),
        expected_rows,
        "a second rowset restarts at rowset element 1"
    );
    assert_all_columns_are_unassociated(stmt, 40);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn fetch_scroll_large_rowset_retains_row_error_records() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, MANY_QUERY);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 20),
        SQL_SUCCESS
    );
    let mut dates = [0u8; 20 * 6];
    let mut indicators = [0isize; 20];
    bind_date_rowset(stmt, &mut dates, &mut indicators);
    let mut status = [SQL_ROW_NOROW; 20];
    let mut rows_fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast(),),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            (&mut rows_fetched as *mut SQLULEN).cast(),
        ),
        SQL_SUCCESS
    );

    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_ERROR,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(rows_fetched, 20);
    assert_eq!(status, [SQL_ROW_ERROR; 20]);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 20);
    assert_eq!(
        sql_states(SQL_HANDLE_STMT, stmt),
        vec!["07006".to_owned(); 20],
        "SQLFetchScroll posts no 01S01 marker"
    );
    assert_eq!(
        diag_row_numbers(stmt, 20),
        (1..=20).collect::<Vec<SQLLEN>>()
    );
    assert_all_columns_are_unassociated(stmt, 20);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn fetch_scroll_large_rowset_mixed_outcomes() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, MANY_QUERY);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 20),
        SQL_SUCCESS
    );
    // A two-byte character target fits rows 1-9 (`"1"` plus NUL); rows 10-20
    // lose whole digits and are `22003`.
    let mut data = [0u8; 20 * 2];
    let mut indicators = [0isize; 20];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            2,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 20];
    let mut rows_fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast(),),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            (&mut rows_fetched as *mut SQLULEN).cast(),
        ),
        SQL_SUCCESS
    );

    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS_WITH_INFO,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(rows_fetched, 20);
    let mut expected_status = [SQL_ROW_SUCCESS; 20];
    for slot in &mut expected_status[9..] {
        *slot = SQL_ROW_ERROR;
    }
    assert_eq!(status, expected_status);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 11);
    assert_eq!(
        sql_states(SQL_HANDLE_STMT, stmt),
        vec!["22003".to_owned(); 11]
    );
    assert_eq!(
        diag_row_numbers(stmt, 11),
        (10..=20).collect::<Vec<SQLLEN>>()
    );
    assert_all_columns_are_unassociated(stmt, 11);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The per-row scratch sink holds every bound column's record plus `01S01`
/// for one row (`bound_columns = 20`, cap 41 = `2 * 20 + 1`). Nineteen columns
/// truncate fractionally (`01S07`) and the last rejects the date target
/// (`07006`), so the row has 20 records before the copy; under the default
/// 16-record cap the warnings would have been evicted before the copy.
#[test]
fn extended_fetch_twenty_bound_columns_keep_the_row_group() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, WIDE_ROW_QUERY);
    let mut longs = [0i32; 19];
    let mut date = [0u8; 6];
    let mut indicators = [0isize; 20];
    let (warning_indicators, date_indicator) = indicators.split_at_mut(19);
    for (offset, (long, indicator)) in longs.iter_mut().zip(warning_indicators).enumerate() {
        assert_eq!(
            bind(
                stmt,
                (offset + 1) as SQLUSMALLINT,
                SQL_C_SLONG,
                std::ptr::from_mut(long).cast(),
                0,
                std::ptr::from_mut(indicator),
            ),
            SQL_SUCCESS
        );
    }
    assert_eq!(
        bind(
            stmt,
            20,
            SQL_C_TYPE_DATE,
            date.as_mut_ptr().cast(),
            0,
            std::ptr::from_mut(&mut date_indicator[0]),
        ),
        SQL_SUCCESS
    );

    let mut row_count: SQLULEN = 0;
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS_WITH_INFO,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 1);
    assert_eq!(status, [SQL_ROW_ERROR]);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 21);
    let mut expected_states = vec!["07006".to_owned(), "01S01".to_owned()];
    expected_states.extend((0..19).map(|_| "01S07".to_owned()));
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), expected_states);
    assert_eq!(diag_row_numbers(stmt, 21), vec![1; 21]);
    assert_all_columns_are_unassociated(stmt, 21);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A whole-function bound-row failure (`BoundRow::FunctionError`) is not a
/// row group: `SQLFetchScroll` leaves `SQL_DIAG_ROW_NUMBER` and
/// `SQL_DIAG_COLUMN_NUMBER` at `-1`.
#[test]
fn fetch_scroll_function_error_keeps_no_row_number() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-malformed-cell");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, CUSTOMER_ID_QUERY);
    let mut data = [0i32; 1];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_ERROR,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        diagnostics(SQL_HANDLE_STMT, stmt),
        "HY000: [Flex Connect][flex-odbc]column \"customer_id\": SQL type 4 does not accept the cell carries text"
    );
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 1);
    let (row_return, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(row_return, SQL_SUCCESS);
    assert_eq!(row, -1);
    let (column_return, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(column_return, SQL_SUCCESS);
    assert_eq!(column, -1);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The same whole-function failure through `SQLExtendedFetch` posts no
/// `01S01` row group and keeps both row and column numbers at `-1`.
#[test]
fn extended_fetch_function_error_keeps_no_row_number() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("exec-malformed-cell");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    execute(stmt, CUSTOMER_ID_QUERY);
    let mut data = [0i32; 1];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let mut row_count: SQLULEN = 0;
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_ERROR,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        diagnostics(SQL_HANDLE_STMT, stmt),
        "HY000: [Flex Connect][flex-odbc]column \"customer_id\": SQL type 4 does not accept the cell carries text"
    );
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 1);
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), ["HY000"]);
    let (row_return, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(row_return, SQL_SUCCESS);
    assert_eq!(row, -1);
    let (column_return, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(column_return, SQL_SUCCESS);
    assert_eq!(column, -1);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQL_RD_OFF` still fills the call's `RowCountPtr`/`RowStatusArray` but writes
/// no bound buffer and opens no `01S01` group, even for a target that would
/// otherwise truncate.
#[test]
fn retrieve_data_off_extended_fetch() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    set_rowset_size(stmt, 2);
    // A four-byte character target truncates the first row, so `SQL_RD_ON`
    // would produce a `01S01`/`01004` group for it.
    const SENTINEL: u8 = 0x7F;
    const INDICATOR_SENTINEL: SQLLEN = -99_999;
    let mut data = [SENTINEL; 8];
    let mut indicators = [INDICATOR_SENTINEL; 2];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            4,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    execute(stmt, NAME_QUERY);

    let mut row_count: SQLULEN = 0;
    let mut status = [0u16; 2];
    assert_eq!(
        extended_fetch(stmt, &mut row_count, &mut status),
        SQL_SUCCESS,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count, 2);
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(data, [SENTINEL; 8], "the bound data buffer was written");
    assert_eq!(
        indicators, [INDICATOR_SENTINEL; 2],
        "the bound indicator buffers were written"
    );
    assert!(
        sql_states(SQL_HANDLE_STMT, stmt).is_empty(),
        "a SQL_RD_OFF fetch must post no per-row diagnostic: {:?}",
        sql_states(SQL_HANDLE_STMT, stmt)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
