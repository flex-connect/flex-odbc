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

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const NULL_QUERY: &[u8] =
    b"select cast(null as int) as nullable_value from customers order by customer_id\0";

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

/// Every diagnostic SQLSTATE on the statement, in record order.
fn sql_states(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> Vec<String> {
    let mut states = Vec::new();
    for record in 1..=16 {
        let (return_code, state) = get_diag_rec(handle_type, handle, record);
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            break;
        }
        states.push(state.unwrap_or_default());
    }
    states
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
    // The warning row's group opens with `01S01`, then the conversion warning.
    assert_eq!(sql_states(SQL_HANDLE_STMT, stmt), ["01S01", "01004"]);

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
    // Each failed row's error record precedes its `01S01` group marker, and
    // the sink's rank insertion keeps every error before every warning.
    assert_eq!(
        sql_states(SQL_HANDLE_STMT, stmt),
        ["22002", "22002", "01S01", "01S01"]
    );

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
