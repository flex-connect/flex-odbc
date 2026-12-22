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

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";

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
