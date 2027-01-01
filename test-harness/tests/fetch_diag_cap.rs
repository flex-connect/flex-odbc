//! Green behavior-preservation guard for the MEM010-fetch-diagnostic-cap-growth fetch diagnostic cap spec
//! (`docs/test-specs/phase-0/refactor-m10-fetch-diag-cap.md`).
//!
//! The fix lowers `MAX_FETCH_RECORDS` to a fixed 1,024 records. That constant
//! is private to the sdk crate and cannot be observed through FFI, so the red
//! cap assertions are the in-crate unit tests required by the spec. These tests
//! guard the observable behavior on a rowset whose formula cap (80) is below
//! both the old and the new ceiling: per-row diagnostics are retained with
//! their row numbers and status array, mixed outcomes keep only the failed
//! rows, and diagnostics persist after the fetch returns until the next
//! statement call clears them.

#![allow(clippy::expect_used, clippy::panic, clippy::too_many_lines)]

use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_TYPE_DATE};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const MANY_QUERY: &[u8] = b"select n from many_rows\0";

const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;
const SQL_NO_COLUMN_NUMBER: SQLINTEGER = -1;

/// `SidecarConfig` mutates process-global `MOCK_SIDECAR_*` variables, so tests
/// in this binary serialize their whole body even if run in parallel.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mock() -> SidecarConfig {
    SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))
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
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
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

fn free_all(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// 3.x `SQLFetchScroll` rowset 20 retains one `07006` record per failed row
/// with the rowset-element row number and the matching status array.
#[test]
fn fetch_scroll_rowset_retains_row_error_records_with_status_array() {
    let _serial = serial();
    let _config = mock();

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
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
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

    free_all(env, dbc, stmt);
}

/// 2.x `SQLExtendedFetch` rowset 20 retains the grouped `[07006, 01S01]`
/// records per failed row with the same row numbers and status array.
///
/// The reference requires `01S01` first in each row group; the host emits the
/// failed column's `07006` before `01S01` (documented deviation CMP010 in
/// `docs/audits/compliance/agreed-findings.md`, same assertion as
/// `test-harness/tests/statement_extended_fetch.rs`).
#[test]
fn extended_fetch_rowset_groups_retain_status_array() {
    let _serial = serial();
    let _config = mock();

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

    free_all(env, dbc, stmt);
}

/// Mixed row outcomes retain only the failed rows' `22003` records, at their
/// rowset-element row numbers, while the status array still lists every row.
#[test]
fn fetch_scroll_mixed_outcomes_retains_only_failed_rows() {
    let _serial = serial();
    let _config = mock();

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
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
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

    free_all(env, dbc, stmt);
}

/// Diagnostics stay on the statement after the fetch returns (reads do not
/// clear them) until the next nondiagnostic statement call clears them and
/// resets the sink.
#[test]
fn fetch_diagnostics_persist_after_return_until_next_statement_call() {
    let _serial = serial();
    let _config = mock();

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
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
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

    // Repeated diagnostic reads after the fetch returns still see all 20
    // records: read entrypoints do not clear the statement diagnostics.
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt), (SQL_SUCCESS, 20));
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt), (SQL_SUCCESS, 20));
    assert_eq!(
        sql_states(SQL_HANDLE_STMT, stmt),
        vec!["07006".to_owned(); 20]
    );
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt).1, 20);

    // A nondiagnostic statement call clears the previous fetch's records.
    assert_eq!(row_count(stmt).0, SQL_SUCCESS);
    assert_eq!(get_diag_field(SQL_HANDLE_STMT, stmt), (SQL_SUCCESS, 0));
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1), (SQL_NO_DATA, None));

    free_all(env, dbc, stmt);
}
