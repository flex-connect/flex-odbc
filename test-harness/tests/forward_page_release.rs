//! Green behavior-preservation guard for the MEM011-page-request-old-page-coexist forward-only page release
//! spec (`docs/test-specs/phase-0/refactor-m11-page-overlap.md`).
//!
//! The fix releases the consumed rows of a fully consumed forward-only page
//! before the host sends the next `FetchRequest`, while keeping the page's
//! `has_more`/position metadata and the current row. `Cursor.page` is private
//! to `sdk/src/odbc/result_set.rs`, so this crate cannot observe the released
//! buffer; the red assertion is the in-crate unit test required by the spec.
//! These tests guard the observable behavior end to end through FFI against
//! the mock sidecar's deterministic `fetch-batches` mode: a single-row
//! `SQLFetch`, a block rowset, `SQLGetData`, and `SQL_ATTR_MAX_ROWS` still
//! cross the page boundary with the same rows, row numbers, statuses, and
//! `SQL_NO_DATA`.

#![allow(clippy::expect_used, clippy::panic, clippy::too_many_lines)]

use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NORMAL_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";

/// A bound data buffer left at this sentinel means the driver wrote nothing.
const SLONG_SENTINEL: i32 = 0x7F7F_7F7F;
/// A bound indicator cell left at this sentinel means the driver wrote nothing.
const INDICATOR_SENTINEL: SQLLEN = -99_999;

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

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn get_ulen(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLULEN) {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is the
    // SQLULEN width `SQL_ATTR_ROW_NUMBER` uses.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLULEN>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn bind_slong(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    data: *mut c_void,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the binding
    // is in effect and sizes them for a `SQL_C_SLONG` target.
    unsafe { SQLBindCol(stmt, column, SQL_C_SLONG, data, 0, indicator) }
}

fn report_count(config: &SidecarConfig, line: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn free_all(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Single-row `SQLFetch` returns all six rows across the page boundary, reports
/// row numbers 1..=6, and ends with repeated `SQL_NO_DATA`.
#[test]
fn single_row_fetch_spans_the_page_boundary() {
    let _serial = serial();
    let config = mock();
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    let mut data = [SLONG_SENTINEL; 1];
    let mut indicator = [INDICATOR_SENTINEL; 1];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicator.as_mut_ptr()),
        SQL_SUCCESS
    );
    execute(stmt, NORMAL_QUERY);

    for row in 1..=6i32 {
        data = [SLONG_SENTINEL];
        indicator = [INDICATOR_SENTINEL];
        assert_eq!(fetch(stmt), SQL_SUCCESS, "fetch row {row}");
        assert_eq!((data[0], indicator[0]), (row, 4), "row {row}");
        assert_eq!(
            get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
            (SQL_SUCCESS, row as SQLULEN),
            "row number after row {row}"
        );
    }
    assert_eq!(
        report_count(&config, "request fetch"),
        1,
        "the continuation page is requested once"
    );
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request fetch"), 1);

    free_all(env, dbc, stmt);
}

/// A block rowset of three spans the one-row initial page and the five-row
/// continuation page: 3 rows, 3 rows, then `SQL_NO_DATA` with rows-fetched 0.
#[test]
fn block_rowset_spans_the_page_boundary() {
    let _serial = serial();
    let config = mock();
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3), SQL_SUCCESS);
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
    assert_eq!(
        report_count(&config, "request fetch"),
        1,
        "both rowsets share the single continuation page"
    );

    fetched = 99;
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetched, 0);

    free_all(env, dbc, stmt);
}

/// `SQLGetData` reads the current row after the page boundary: the second
/// single-row fetch positions row 2 from the continuation page.
#[test]
fn sql_get_data_after_page_boundary() {
    let _serial = serial();
    let config = mock();
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS, "row 2 crosses the page boundary");
    assert_eq!(report_count(&config, "request fetch"), 1);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 2));

    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2"));
    assert_eq!(indicator, Some(1));

    free_all(env, dbc, stmt);
}

/// `SQL_ATTR_MAX_ROWS = 5` with a rowset of 3 caps the continuation across the
/// page boundary: 3 rows, then 2 rows plus `SQL_ROW_NOROW`, then `SQL_NO_DATA`.
#[test]
fn max_rows_caps_the_rowset_across_the_page_boundary() {
    let _serial = serial();
    let config = mock();
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 5), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3), SQL_SUCCESS);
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
    assert_eq!(
        (fetched, statuses),
        (2, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_NOROW])
    );

    fetched = 99;
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetched, 0);

    free_all(env, dbc, stmt);
}
