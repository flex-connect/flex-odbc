//! SDK conformance: `SQLSetPos` positioned update, delete, refresh, and
//! position (ADR 0010 decision 13).
//!
//! This is a host-only, reference-derived slice with no SQL Server capture. The
//! reference decides the SQLSTATEs; the mock sidecar's `set-pos` mode advertises
//! `supports_set_pos` and mutates its static snapshot. `SQL_POSITION` is
//! host-local and never crosses the wire, so it works without the capability.
//!
//! The file is red until the coder lands `SQLSetPos`, the `SQL_POSITION`/
//! `SQL_LOCK_*`/`SQL_ROW_*`/`SQL_COLUMN_IGNORE` constants, and the `set-pos`
//! mock mode.

// The host reads several length/indicator buffers through the raw pointer bound
// earlier, so the assignment to the local is never read again by this crate.
#![allow(unused_assignments)]
#![allow(clippy::too_many_lines)]

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::{SQL_C_BINARY, SQL_C_CHAR, SQL_C_SLONG, SQL_C_WCHAR};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const TEXT_QUERY: &[u8] = b"select name from customers order by customer_id\0";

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

fn statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    stmt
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

fn get_uinteger(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is the
    // SQLUINTEGER width the concurrency attribute uses.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn get_ulen(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLULEN) {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is SQLULEN
    // wide, which SQL_ATTR_ROW_NUMBER writes.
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

fn get_data_slong(stmt: SQLHSTMT, column: SQLUSMALLINT) -> (SQLRETURN, i32, SQLLEN) {
    let mut value: i32 = 0;
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement handle is live and the buffers are sized for the
    // SQL_C_SLONG target.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            column,
            SQL_C_SLONG,
            std::ptr::addr_of_mut!(value).cast(),
            0,
            &mut indicator,
        )
    };
    (return_code, value, indicator)
}

/// `SQLSetPos`. `RowNumber` is 1-based; the operation and lock arguments are the
/// raw `SQL_*` values.
fn set_pos(
    stmt: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the call has no out pointers.
    unsafe { SQLSetPos(stmt, row_number, operation, lock_type) }
}

fn exec_query(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = QUERY.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn exec_text_query(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = TEXT_QUERY.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn static_cursor(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
}

fn lock_concurrency(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
}

fn set_rowset_size(stmt: SQLHSTMT, size: usize) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, size as isize),
        SQL_SUCCESS
    );
}

fn bind_slong(stmt: SQLHSTMT, target: *mut i32, indicator: *mut SQLLEN) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the binding
    // is in effect; a fixed C target ignores BufferLength.
    unsafe { SQLBindCol(stmt, 1, SQL_C_SLONG, target.cast(), 0, indicator) }
}

fn bind_char(
    stmt: SQLHSTMT,
    target: *mut u8,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: as above, with a character target sized by the caller.
    unsafe { SQLBindCol(stmt, 1, SQL_C_CHAR, target.cast(), buffer_length, indicator) }
}

fn teardown(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn set_pos_update_then_refresh_reads_new_value() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data, 1);
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    data = 42;
    indicator = 0;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);

    // The sidecar mutated its snapshot; a refresh returns the new value.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "refresh: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS]);
    assert_eq!(data, 42);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_refresh_preserves_value_and_sets_success() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_SUCCESS]);
    assert_eq!(data, 1);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_delete_then_refresh_is_hy109() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "delete: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_DELETED]);

    // The row was deleted; a refresh of it is HY109 and marks the status error.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "refresh deleted row");
    assert_eq!(status, [SQL_ROW_ERROR]);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_position_succeeds_without_capability() {
    // SQL_POSITION is host-local and needs no `supports_set_pos`.
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    // The position operation leaves the status untouched.
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    let mut value: i32 = 0;
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement is positioned on row 1 and the buffers are sized for
    // the SQL_C_SLONG target.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::addr_of_mut!(value).cast(),
            0,
            &mut indicator,
        )
    };
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 1);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_position_zero_is_hy109() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "position row zero");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_without_bulk_is_hyc00() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // RowNumber 0 is the bulk form; this slice defers it.
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "multirow refresh");
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "multirow update");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_row_number_beyond_rowset_is_hy107() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    set_rowset_size(stmt, 2);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            3,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY107", "row beyond rowset");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_forward_only_is_hy109() {
    // The forward-only cursor cannot be positioned within a rowset.
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "forward-only position");
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "forward-only update");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_no_cursor_is_hy010() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Never executed: no open cursor.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "no cursor");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_before_start_and_after_end_are_24000() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    // Executed but never fetched: the cursor is before the start.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "before start");

    // Fetch all six rows plus the NO_DATA call so the cursor is past the end.
    for expected in [SQL_SUCCESS; 6] {
        assert_eq!(
            fetch(stmt),
            expected,
            "{}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "after end");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_invalid_operation_and_lock_are_hy092() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);

    // Operation and lock validation precede the positioned-row check.
    assert_eq!(
        set_pos(stmt, 1, 99, SQL_LOCK_NO_CHANGE as SQLUSMALLINT),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "invalid operation");
    assert_eq!(set_pos(stmt, 1, SQL_REFRESH as SQLUSMALLINT, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "invalid lock");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_unsupported_locks_are_hyc00() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_EXCLUSIVE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "exclusive lock");
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_UNLOCK as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "unlock");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_add_is_hyc00() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "add");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_delete_read_only_concurrency_is_hy092() {
    // The read-only concurrency (the default) rejects update and delete.
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "update read-only");
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "delete read-only");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_refresh_without_capability_is_hyc00() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "refresh without capability");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_no_updatable_columns_is_21s02() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // No columns bound: nothing is updatable.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "21S02", "no columns");

    // A bound column whose length/indicator is SQL_COLUMN_IGNORE is omitted.
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = SQL_COLUMN_IGNORE;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "21S02", "ignored column");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_negative_length_is_hy090() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_char(
            stmt,
            data.as_mut_ptr(),
            data.len() as SQLLEN,
            &mut indicator
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 1);

    // -7 is not a special length/indicator value.
    indicator = -7;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative length");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_nts_reads_nul_terminated_text() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_char(
            stmt,
            data.as_mut_ptr(),
            data.len() as SQLLEN,
            &mut indicator
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 1);

    data[..3].copy_from_slice(b"42\0");
    indicator = NTS as SQLLEN;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data_slong(stmt, 1).1, 42);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_nts_reads_nul_terminated_wide_text() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data = [0u16; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_raw(
            stmt,
            1,
            SQL_C_WCHAR,
            data.as_mut_ptr().cast(),
            std::mem::size_of_val(&data) as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_text_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    let text: Vec<u16> = "Amy\0".encode_utf16().collect();
    data[..text.len()].copy_from_slice(&text);
    indicator = NTS as SQLLEN;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).1, Some("Amy".to_owned()));

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_nts_reads_nul_terminated_binary() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_raw(
            stmt,
            1,
            SQL_C_BINARY,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_text_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    data[..4].copy_from_slice(b"Amy\0");
    indicator = NTS as SQLLEN;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).1, Some("Amy".to_owned()));

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_nts_on_fixed_target_is_hy090() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    indicator = NTS as SQLLEN;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "SQL_NTS on SQL_C_SLONG");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_null_data_pointer_rules() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_char(stmt, std::ptr::null_mut(), 8, &mut indicator),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // A null data pointer with a non-zero length is HY090.
    indicator = 5;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "null pointer length 5");
    indicator = NTS as SQLLEN;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "null pointer SQL_NTS");

    // A null data pointer with length 0 is HY009.
    indicator = 0;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null pointer length 0");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_update_data_at_execution_length_is_hyc00() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_char(
            stmt,
            data.as_mut_ptr(),
            data.len() as SQLLEN,
            &mut indicator
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // SQL_LEN_DATA_AT_EXEC(0) == -100: data-at-execution columns are deferred.
    indicator = -100;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "data-at-execution length");

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_null_status_pointer_succeeds() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    // No SQL_ATTR_ROW_STATUS_PTR is set.
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    data = 42;
    indicator = 0;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(data, 42);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_row_status_norow_target_is_hy109() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    set_rowset_size(stmt, 4);
    let mut status = [SQL_ROW_NOROW; 4];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_SUCCESS; 4]);
    // The second page holds rows 5-6 and two NOROW elements.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        status,
        [
            SQL_ROW_SUCCESS,
            SQL_ROW_SUCCESS,
            SQL_ROW_NOROW,
            SQL_ROW_NOROW,
        ]
    );

    // Target a NOROW element: it was not fetched, so it cannot be refreshed.
    assert_eq!(
        set_pos(
            stmt,
            3,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "not-fetched row");
    assert_eq!(status[2], SQL_ROW_ERROR);

    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_get_functions_reports_supported() {
    // SQL_API_SQLSETPOS == 68 is reported even without the capability.
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (return_code, supported) = get_functions(dbc, 68);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(supported, vec![SQL_TRUE]);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn set_pos_concurrency_with_capability() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // A static cursor accepts LOCK with the capability, so it is not
    // substituted.
    static_cursor(stmt);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_LOCK as SQLUINTEGER)
    );

    // VALUES is unsupported; the ADR substitutes LOCK with 01S02.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_VALUES),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "concurrency substitution");
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_LOCK as SQLUINTEGER)
    );

    teardown(env, dbc, stmt);
}

#[test]
fn authorization_deny_on_set_pos_returns_42000() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    sidecar.set_env("MOCK_SIDECAR_AUTHZ_DENY", "set_pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "42000", "set_pos denied");
    let diagnostic = diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        diagnostic.contains("Request denied by the server authorization policy"),
        "{diagnostic}"
    );

    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "the session stays usable: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    teardown(env, dbc, stmt);
}

/// `SQL_UPDATE` positions the cursor on `RowNumber` and refreshes the buffered
/// row: a following `SQLGetData` reads the new value without `SQL_REFRESH`
/// (ADR 0010 decision 13, `DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row`).
#[test]
fn set_pos_update_positions_on_row_and_refreshes_buffered_row() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    // Column-wise binding over a rowset of two: element 1 is row 2's cell.
    let mut data = [0i32; 2];
    let mut indicators = [0isize; 2];
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 2];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data, [1, 2]);
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 1),
        "the fetched rowset positions on its first row"
    );

    data[1] = 42;
    indicators[1] = 0;
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 2),
        "SQL_UPDATE positions the cursor on RowNumber"
    );

    // The buffered row is refreshed and positioned: no intervening SQL_REFRESH.
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 42);

    // Row 1 is unchanged and still readable after SQL_POSITION 1.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 1);
    assert_eq!(data, [1, 42]);

    teardown(env, dbc, stmt);
}

/// `SQL_DELETE` positions the cursor on the deleted row: `SQL_ATTR_ROW_NUMBER`
/// and `SQLGetData` are `HY109`, not the previously current row
/// (ADR 0010 decisions 13 and 15).
#[test]
fn set_pos_delete_positions_on_deleted_row() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    let mut status = [SQL_ROW_NOROW; 2];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));

    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "delete: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_DELETED]);

    // The positioned row is the deleted row 2, not the previous row 1.
    let (return_code, _) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY109",
        "row number on a deleted positioned row",
    );
    let (return_code, _, _) = get_data_slong(stmt, 1);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY109",
        "get data on a deleted positioned row",
    );

    teardown(env, dbc, stmt);
}

/// A rowset-size-1 `SQL_UPDATE` refreshes the buffered row, so a following
/// `SQLGetData` reads the new value without `SQL_REFRESH`.
#[test]
fn set_pos_update_rowset_one_refreshes_buffered_row() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(data, 1);
    assert_eq!(status, [SQL_ROW_SUCCESS]);

    data = 42;
    indicator = 0;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);

    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 42);

    teardown(env, dbc, stmt);
}

/// `SQL_UPDATE` reads the bound column at the row-wise, bind-offset-shifted
/// element for `RowNumber` (rowset buffer element `RowNumber - 1`), not
/// element 0 (sqlsetpos-positioning.md consequence 2).
#[test]
fn set_pos_update_row_wise_with_bind_offset_reads_target_element() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    // Row-wise binding with stride 16 and a bind offset cell of 8: the bound
    // base addresses sit 8 bytes into padded arrays, so element 0 is at
    // base + 8 and element 1 at base + 8 + 16.
    const STRIDE: isize = 16;
    const OFFSET: isize = 8;
    let mut data = [0i32; 12];
    let mut indicators = [0isize; 8];
    let mut offset: SQLLEN = OFFSET;
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, STRIDE),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_BIND_OFFSET_PTR,
            std::ptr::addr_of_mut!(offset).cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    // Base addresses 8 bytes into the padded arrays: data index 2 (8 bytes)
    // and indicator index 1 (8 bytes).
    // SAFETY: both arrays outlive the binding and hold the offset-shifted
    // elements.
    let base_data = unsafe { data.as_mut_ptr().add(2) };
    // SAFETY: as above, for the indicator array.
    let base_indicators = unsafe { indicators.as_mut_ptr().add(1) };
    assert_eq!(bind_slong(stmt, base_data, base_indicators), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 2];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // Element 0 is data index 4 (base 2 + offset 2) and indicator index 2;
    // element 1 is data index 8 (base 2 + offset 2 + stride 4) and indicator
    // index 4.
    assert_eq!(data[4], 1);
    assert_eq!(data[8], 2);
    assert_eq!(
        [data[2], data[6]],
        [0, 0],
        "the unshifted element addresses stay untouched"
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);

    data[8] = 42;
    indicators[4] = 0;
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 2));

    // The host read element 1, not element 0.
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 42);

    // Row 1's element was untouched and remains readable.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 1);
    assert_eq!(data[4], 1);

    teardown(env, dbc, stmt);
}

/// A block rowset spanning sidecar pages keeps the host O(one page)
/// (ADR 0010 decision 9): `SQL_UPDATE` on a target row outside the buffered
/// page still positions on it and makes the mutated row the current row
/// through the existing `set_pos` REFRESH reply (one-row page, no wire
/// change). `SQL_POSITION` still reaches a row in the buffered page.
#[test]
fn set_pos_update_across_page_boundary_positions_target_row() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 600);
    // Column-wise binding over a 600-row rowset. The mock's static page cap is
    // 500 rows, so rows 1-600 arrive across pages 1-500 and 501-1000 and the
    // host's buffered page is 501-1000.
    let mut data = vec![0i32; 600];
    let mut indicators = vec![0isize; 600];
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut status = vec![SQL_ROW_NOROW; 600];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    let mut query = b"select n from many_rows\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data[0], 1);
    assert_eq!(data[1], 2);
    assert_eq!(data[599], 600);
    assert_eq!(status[0], SQL_ROW_SUCCESS);
    assert_eq!(status[1], SQL_ROW_SUCCESS);

    // Row 2 is outside the buffered page (501-1000) but inside the rowset.
    data[1] = 42;
    indicators[1] = 0;
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status[0], SQL_ROW_SUCCESS);
    assert_eq!(status[1], SQL_ROW_UPDATED);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 2),
        "SQL_UPDATE positions the cursor on RowNumber across pages"
    );
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 42);

    // Row 501 is in the buffered page and remains positionable.
    assert_eq!(
        set_pos(
            stmt,
            501,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, value, _) = get_data_slong(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 501);

    teardown(env, dbc, stmt);
}

// ---- Multirow SQLSetPos (RowNumber = 0) and the SQL_ADD alias (ADR 0040) ----

use flex_odbc::odbc::SQL_C_VARBOOKMARK;

const DIAG_ROW_NUMBER: SQLSMALLINT = -1248;

fn bind_raw(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    c_type: SQLSMALLINT,
    target: *mut c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while bound.
    unsafe { SQLBindCol(stmt, column, c_type, target, buffer_length, indicator) }
}

fn bind_bookmark_variable(stmt: SQLHSTMT, target: *mut u64, indicator: *mut SQLLEN) -> SQLRETURN {
    bind_raw(stmt, 0, SQL_C_VARBOOKMARK, target.cast(), 8, indicator)
}

fn variable_bookmarks(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
}

fn bulk(stmt: SQLHSTMT, operation: SQLUSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLBulkOperations(stmt, operation) }
}

fn set_row_operation_pointer(stmt: SQLHSTMT, operations: *mut SQLUSMALLINT) -> SQLRETURN {
    set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, operations.cast())
}

fn diag_row_number(stmt: SQLHSTMT, record: SQLSMALLINT) -> SQLLEN {
    let mut value: SQLLEN = 0;
    // SAFETY: the statement handle is live and the cell is SQLLEN wide.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            record,
            DIAG_ROW_NUMBER,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "diag row number");
    value
}

fn bulk_mode() -> SidecarConfig {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("bulk");
    sidecar
}

#[allow(clippy::type_complexity)]
fn multirow_setup(
    dbc: SQLHDBC,
    size: usize,
) -> (
    SQLHSTMT,
    Vec<i32>,
    Vec<SQLLEN>,
    Vec<SQLUSMALLINT>,
    Box<SQLULEN>,
) {
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, size);
    let mut data = vec![0i32; size];
    let mut indicators = vec![0 as SQLLEN; size];
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut status = vec![SQL_ROW_NOROW; size];
    let mut fetched = Box::new(0 as SQLULEN);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            fetched.as_mut() as *mut SQLULEN as *mut c_void,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_FIRST, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    (stmt, data, indicators, status, fetched)
}

#[test]
fn set_pos_multirow_validation_order() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // Forward-only cursor is HY109 before the capability check.
    let stmt = statement(dbc);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "forward-only multirow");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Unfetched static cursor is 24000 before the capability check.
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "unfetched multirow");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Positioned static without bulk is HYC00.
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "no multirow capability");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // RowNumber 0 with SQL_POSITION is HY109, also in bulk mode.
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "position zero");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    teardown(env, dbc, statement(dbc));
}

#[test]
fn set_pos_multirow_refresh_rows_refreshes_all() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, mut status, fetched) = multirow_setup(dbc, 2);
    assert_eq!(data, [1, 2]);
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(*fetched, 2);
    let (_, before_row) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    let mut operations = [SQL_ROW_IGNORE, SQL_ROW_PROCEED];
    assert_eq!(
        set_row_operation_pointer(stmt, operations.as_mut_ptr()),
        SQL_SUCCESS
    );
    data.fill(99);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data, [1, 2]);
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(*fetched, 2);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).1, before_row);

    // DELETED and NOROW elements are skipped and remain.
    status[1] = SQL_ROW_NOROW;
    data.copy_from_slice(&[77, 88]);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_NOROW]);
    assert_eq!(*fetched, 1);
    assert_eq!(data, [1, 88]);
    status[1] = SQL_ROW_DELETED;
    data.copy_from_slice(&[66, 88]);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_DELETED]);
    assert_eq!(*fetched, 1);
    assert_eq!(data, [1, 88]);
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_update_rows_applies_row_operation_array() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, status, fetched) = multirow_setup(dbc, 3);
    assert_eq!(data, [1, 2, 3]);
    assert_eq!(status, [SQL_ROW_SUCCESS; 3]);
    let (_, before_row) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    let mut operations = [SQL_ROW_PROCEED, SQL_ROW_IGNORE, SQL_ROW_PROCEED];
    assert_eq!(
        set_row_operation_pointer(stmt, operations.as_mut_ptr()),
        SQL_SUCCESS
    );
    data.copy_from_slice(&[101, 102, 103]);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
    assert_eq!(*fetched, 2);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    // Ignored element data stays untouched.
    assert_eq!(data, [101, 102, 103]);

    // The buffered page reflects the updated rows; row 2 is untouched.
    for (row, expected) in [(1, 101), (2, 2), (3, 103)] {
        assert_eq!(
            set_pos(
                stmt,
                row,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS
        );
        assert_eq!(get_data_slong(stmt, 1).1, expected);
    }
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_update_nts_reads_nul_terminated_text() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    let mut data = [0u8; 16];
    let mut indicators = [0 as SQLLEN; 2];
    assert_eq!(
        bind_char(stmt, data.as_mut_ptr(), 8, indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 2];
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    data[..3].copy_from_slice(b"21\0");
    data[8..11].copy_from_slice(b"22\0");
    indicators.fill(NTS as SQLLEN);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    for (row, expected) in [(1, 21), (2, 22)] {
        assert_eq!(
            set_pos(
                stmt,
                row,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS
        );
        assert_eq!(get_data_slong(stmt, 1).1, expected);
    }
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_update_nts_on_fixed_target_is_hy090() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, _data, mut indicators, status, fetched) = multirow_setup(dbc, 2);
    indicators.fill(NTS as SQLLEN);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    assert_eq!(status, [SQL_ROW_ERROR, SQL_ROW_ERROR]);
    assert_eq!(*fetched, 2);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "multirow NTS on fixed target",
    );
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_delete_rows_applies_row_operation_array() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, _data, _indicators, status, fetched) = multirow_setup(dbc, 3);
    assert_eq!(status, [SQL_ROW_SUCCESS; 3]);
    let (_, before_row) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    let mut operations = [SQL_ROW_PROCEED, SQL_ROW_IGNORE, SQL_ROW_PROCEED];
    assert_eq!(
        set_row_operation_pointer(stmt, operations.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_DELETED, SQL_ROW_SUCCESS, SQL_ROW_DELETED]);
    assert_eq!(*fetched, 2);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).1, before_row);

    // Deleted rows are HY109 afterwards; the ignored row remains refreshable.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "deleted row 1");
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            3,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "deleted row 3");
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_null_and_nonstandard_operation_values() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, status, fetched) = multirow_setup(dbc, 2);
    let (_, before_row) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    // A null operation pointer targets every row.
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    data.copy_from_slice(&[11, 12]);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(*fetched, 2);

    // Any value other than SQL_ROW_IGNORE proceeds.
    let mut operations = [2, SQL_ROW_IGNORE];
    assert_eq!(
        set_row_operation_pointer(stmt, operations.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_DELETED, SQL_ROW_UPDATED]);
    assert_eq!(*fetched, 1);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_per_row_errors_and_rows_fetched() {
    // NOROW/DELETED/ERROR targets are per-row HY109; mixed success is SWI.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt, mut data, mut indicators, mut status, fetched) = multirow_setup(dbc, 4);
        status.copy_from_slice(&[
            SQL_ROW_SUCCESS,
            SQL_ROW_NOROW,
            SQL_ROW_DELETED,
            SQL_ROW_ERROR,
        ]);
        data.copy_from_slice(&[10, 20, 30, 40]);
        indicators.fill(4);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_UPDATE as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            status,
            [SQL_ROW_UPDATED, SQL_ROW_ERROR, SQL_ROW_ERROR, SQL_ROW_ERROR]
        );
        assert_eq!(*fetched, 4);
        assert_eq!(diag_row_number(stmt, 1), 2);
        teardown(env, dbc, stmt);
    }

    // A target past the snapshot is per-row HY109; rows fetched is targeted.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt, mut data, mut indicators, mut status, fetched) = multirow_setup(dbc, 2);
        assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 6), SQL_SUCCESS);
        // Override the NOROW element to claim a target past the snapshot.
        status[1] = SQL_ROW_SUCCESS;
        data[1] = 22;
        indicators.fill(4);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_UPDATE as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_ERROR]);
        assert_eq!(*fetched, 2);
        assert_eq!(diag_row_number(stmt, 1), 2);
        teardown(env, dbc, stmt);
    }

    // A sidecar failure on one of several rows is SWI; all fail is SQL_ERROR;
    // a null rows-fetched pointer writes nothing.
    for (knob, expected_code, expected_statuses) in [
        ("2", SQL_SUCCESS_WITH_INFO, [SQL_ROW_UPDATED, SQL_ROW_ERROR]),
        ("all", SQL_ERROR, [SQL_ROW_ERROR, SQL_ROW_ERROR]),
    ] {
        let sidecar = bulk_mode();
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", knob);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt, mut data, mut indicators, status, mut fetched) = multirow_setup(dbc, 2);
        *fetched = 55;
        assert_eq!(
            set_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        data.copy_from_slice(&[31, 32]);
        indicators.fill(4);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_UPDATE as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            expected_code
        );
        assert_eq!(status, expected_statuses);
        assert_eq!(*fetched, 55);
        teardown(env, dbc, stmt);
    }
}

#[test]
fn set_pos_multirow_return_code_rules() {
    // A 01xxx warning on one row is SWI.
    {
        let sidecar = bulk_mode();
        sidecar.set_env("MOCK_SIDECAR_BULK_WARN_ROW", "1");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt, _data, _indicators, status, fetched) = multirow_setup(dbc, 2);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_REFRESH as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(status, [SQL_ROW_SUCCESS_WITH_INFO, SQL_ROW_SUCCESS]);
        assert_eq!(*fetched, 2);
        // A null status pointer is accepted and still reports the warning.
        assert_eq!(
            set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_REFRESH as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        teardown(env, dbc, stmt);
    }

    // All rows warn and N = 1 warn are SWI.
    for size in [2usize, 1] {
        let sidecar = bulk_mode();
        sidecar.set_env("MOCK_SIDECAR_BULK_WARN_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt, _data, _indicators, status, fetched) = multirow_setup(dbc, size);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_REFRESH as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(status, vec![SQL_ROW_SUCCESS_WITH_INFO; size]);
        assert_eq!(*fetched, size);
        teardown(env, dbc, stmt);
    }

    // Zero targeted rows is SQL_SUCCESS with rows fetched 0.
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, _data, _indicators, mut status, fetched) = multirow_setup(dbc, 2);
    status.copy_from_slice(&[SQL_ROW_NOROW, SQL_ROW_NOROW]);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status, [SQL_ROW_NOROW, SQL_ROW_NOROW]);
    assert_eq!(*fetched, 0);
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_multirow_whole_rowset_error() {
    let sidecar = bulk_mode();
    sidecar.set_env("MOCK_SIDECAR_BULK_WHOLE_FAIL", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, mut status, fetched) = multirow_setup(dbc, 2);
    let (_, before_row) = get_ulen(stmt, SQL_ATTR_ROW_NUMBER);
    status.fill(7);
    data.copy_from_slice(&[55, 66]);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "whole-rowset failure");
    assert_eq!(status, [7, 7]);
    assert_eq!(data, [55, 66]);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    // The cursor remains usable and positioned at row 1.
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let _ = fetched;
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_sql_add_alias_inserts_all_rows() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    variable_bookmarks(stmt);
    let mut data = [0i32; 2];
    let mut indicators = [0 as SQLLEN; 2];
    let mut bookmarks = [0u64; 2];
    let mut bookmark_indicators = [0 as SQLLEN; 2];
    let mut status = [SQL_ROW_NOROW; 2];
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_bookmark_variable(
            stmt,
            bookmarks.as_mut_ptr(),
            bookmark_indicators.as_mut_ptr()
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    data.copy_from_slice(&[31, 32]);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(fetched, 2);
    assert_eq!(bookmarks, [7, 8]);
    assert_eq!(bookmark_indicators, [8, 8]);
    // The alias sets bulk_position_undefined, so SQLSetPos reports HY109.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "after SQL_ADD alias");
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_sql_add_alias_honors_row_number() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 2);
    variable_bookmarks(stmt);
    // Extra buffers for the reference's rowset_size + 1 element.
    let mut data = [0i32; 3];
    let mut indicators = [0 as SQLLEN; 3];
    let mut bookmarks = [0u64; 3];
    let mut bookmark_indicators = [0 as SQLLEN; 3];
    let mut status = [SQL_ROW_NOROW; 3];
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_bookmark_variable(
            stmt,
            bookmarks.as_mut_ptr(),
            bookmark_indicators.as_mut_ptr()
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    data.copy_from_slice(&[11, 22, 33]);
    indicators.fill(4);
    status[2] = 99;

    // RowNumber = 2 inserts only element 2.
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_ADDED, 99]);
    assert_eq!(fetched, 1);
    assert_eq!(bookmarks[1], 7);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "after row 2 add");

    // A fetch clears the flag; RowNumber = 3 inserts the extra element.
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    data.copy_from_slice(&[11, 22, 33]);
    indicators.fill(4);
    status[2] = 99;
    assert_eq!(
        set_pos(
            stmt,
            3,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_ADDED]);
    assert_eq!(fetched, 1);
    assert_eq!(bookmarks[2], 8);
    assert_eq!(bookmark_indicators[2], 8);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "after extra-row add");

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    let before = (status, fetched, bookmarks);
    assert_eq!(
        set_pos(
            stmt,
            4,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY107", "past extra row");
    assert_eq!((status, fetched, bookmarks), before);
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_sql_add_alias_capability_and_validation_order() {
    // Without bulk write capability SQL_ADD stays HYC00.
    {
        let _sidecar = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "no bulk write");
        teardown(env, dbc, stmt);
    }

    // With capability: forward-only is HYC00, not HY109.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "forward-only add");
        teardown(env, dbc, stmt);
    }

    // Lock validation, read-only concurrency, and value rules.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_EXCLUSIVE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "exclusive lock");
        assert_eq!(
            set_pos(stmt, 0, SQL_ADD as SQLUSMALLINT, 99 as SQLUSMALLINT),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "invalid lock");
        // The default concurrency is read-only.
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "read-only add");
        teardown(env, dbc, stmt);
    }

    // A bound column past the result set is whole-call 07009.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        lock_concurrency(stmt);
        set_rowset_size(stmt, 2);
        let mut data = [0i32; 2];
        let mut indicators = [0 as SQLLEN; 2];
        assert_eq!(
            bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
            SQL_SUCCESS
        );
        let mut extra = [0i32; 2];
        let mut extra_indicators = [0 as SQLLEN; 2];
        assert_eq!(
            bind_raw(
                stmt,
                2,
                SQL_C_SLONG,
                extra.as_mut_ptr().cast(),
                0,
                extra_indicators.as_mut_ptr()
            ),
            SQL_SUCCESS
        );
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "bound column past result");
        teardown(env, dbc, stmt);
    }

    // Per-row value rules match SQLBulkOperations(SQL_ADD).
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        lock_concurrency(stmt);
        set_rowset_size(stmt, 2);
        let mut data = [0i32; 2];
        let mut indicators = [0 as SQLLEN; 2];
        let mut status = [SQL_ROW_NOROW; 2];
        let mut fetched: SQLULEN = 0;
        assert_eq!(
            bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                std::ptr::addr_of_mut!(fetched).cast(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
        data.copy_from_slice(&[11, 22]);
        indicators.copy_from_slice(&[-5 as SQLLEN, 4]);
        assert_eq!(
            set_pos(
                stmt,
                0,
                SQL_ADD as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(status, [SQL_ROW_ERROR, SQL_ROW_ADDED]);
        assert_eq!(fetched, 2);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative length");
        teardown(env, dbc, stmt);
    }
}

#[test]
fn set_pos_sql_add_alias_rejected_after_bulk_operations() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    lock_concurrency(stmt);
    set_rowset_size(stmt, 1);
    let mut data = [7i32];
    let mut indicators = [4 as SQLLEN];
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(
        bulk(stmt, SQL_ADD),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "after bulk operations");
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_single_row_unchanged_in_bulk_mode() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, status, _fetched) = multirow_setup(dbc, 2);
    assert_eq!(data, [1, 2]);
    assert_eq!(status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    // Validation is unchanged: RowNumber 0 POSITION, past the rowset, locks,
    // and unknown operations.
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "position zero");
    assert_eq!(
        set_pos(
            stmt,
            3,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY107", "past rowset");
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_EXCLUSIVE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "exclusive lock");
    assert_eq!(
        set_pos(
            stmt,
            1,
            99 as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "unknown operation");

    // Position, update, refresh, and delete keep their single-row behavior.
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data_slong(stmt, 1).1, 2);
    data[1] = 22;
    indicators[1] = 4;
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status[1], SQL_ROW_UPDATED);
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data_slong(stmt, 1).1, 22);
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_DELETE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(status[1], SQL_ROW_DELETED);
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "deleted row");
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_optimistic_concurrency_substitution_unchanged() {
    // Bulk mode: VALUES/ROWVER substitute LOCK with 01S02, no comparison.
    {
        let _sidecar = bulk_mode();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        for requested in [SQL_CONCUR_VALUES, SQL_CONCUR_ROWVER] {
            assert_eq!(
                set_attribute(stmt, SQL_ATTR_CONCURRENCY, requested),
                SQL_SUCCESS_WITH_INFO
            );
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "concurrency substitution");
            assert_eq!(
                get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
                (SQL_SUCCESS, SQL_CONCUR_LOCK as SQLUINTEGER)
            );
        }
        set_rowset_size(stmt, 1);
        let mut data = [0i32];
        let mut indicators = [0 as SQLLEN];
        assert_eq!(
            bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(exec_query(stmt), SQL_SUCCESS);
        assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
        data[0] = 44;
        indicators[0] = 4;
        assert_eq!(
            set_pos(
                stmt,
                1,
                SQL_UPDATE as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS,
            "updated without a version/value comparison: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            set_pos(
                stmt,
                1,
                SQL_REFRESH as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS
        );
        assert_eq!(get_data_slong(stmt, 1).1, 44);
        teardown(env, dbc, stmt);
    }

    // Without supports_set_pos: VALUES/ROWVER substitute READ_ONLY.
    {
        let _sidecar = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        static_cursor(stmt);
        for requested in [SQL_CONCUR_VALUES, SQL_CONCUR_ROWVER] {
            assert_eq!(
                set_attribute(stmt, SQL_ATTR_CONCURRENCY, requested),
                SQL_SUCCESS_WITH_INFO
            );
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "concurrency substitution");
            assert_eq!(
                get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
                (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
            );
        }
        teardown(env, dbc, stmt);
    }
}

#[test]
fn set_stmt_attr_row_operation_ptr_read_at_call_time() {
    let _sidecar = bulk_mode();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt, mut data, mut indicators, status, fetched) = multirow_setup(dbc, 2);
    let mut first = [SQL_ROW_IGNORE, SQL_ROW_PROCEED];
    let mut second = [SQL_ROW_PROCEED, SQL_ROW_IGNORE];
    assert_eq!(
        set_row_operation_pointer(stmt, first.as_mut_ptr()),
        SQL_SUCCESS
    );
    // Change the pointer before the call; the call reads the current address.
    assert_eq!(
        set_row_operation_pointer(stmt, second.as_mut_ptr()),
        SQL_SUCCESS
    );
    data.copy_from_slice(&[21, 22]);
    indicators.fill(4);
    assert_eq!(
        set_pos(
            stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_SUCCESS]);
    assert_eq!(*fetched, 1);
    assert_eq!(
        set_pos(
            stmt,
            2,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data_slong(stmt, 1).1, 2);

    // SQL_POSITION ignores the operation array.
    let mut ignore_all = [SQL_ROW_IGNORE, SQL_ROW_IGNORE];
    assert_eq!(
        set_row_operation_pointer(stmt, ignore_all.as_mut_ptr()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_data_slong(stmt, 1).1, 21);

    // SQLBulkOperations ignores the operation array.
    data.copy_from_slice(&[31, 32]);
    indicators.fill(4);
    assert_eq!(
        bulk(stmt, SQL_ADD),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(*fetched, 2);
    teardown(env, dbc, stmt);
}

#[test]
fn set_pos_concurrency_without_capability() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Even a static cursor substitutes READ_ONLY without the capability.
    static_cursor(stmt);
    // Every updatable concurrency substitutes READ_ONLY with 01S02.
    for requested in [SQL_CONCUR_LOCK, SQL_CONCUR_VALUES] {
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_CONCURRENCY, requested),
            SQL_SUCCESS_WITH_INFO
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "concurrency substitution");
        assert_eq!(
            get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
            (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
        );
    }

    teardown(env, dbc, stmt);
}
