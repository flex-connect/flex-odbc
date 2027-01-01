//! SDK conformance: `SQLBulkOperations` and multirow `SQLSetPos` (ADR 0040).
//!
//! Host-only, reference-derived tests with no SQL Server capture. The mock
//! sidecar's `bulk` mode advertises the static cursor, bookmarks, `set_pos`,
//! and `supports_bulk_operations`.

#![allow(unused_assignments)]
#![allow(clippy::too_many_lines)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use flex_odbc::odbc::convert::types::{
    SQL_C_BINARY, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_NUMERIC, SQL_C_SLONG, SQL_C_WCHAR,
};
use flex_odbc_proto::{
    BulkOperation, BulkRequest, BulkRow, HelloRequest, HelloResponse, Operation, Request, request,
};
use flex_odbc_test_harness::*;
use prost::Message;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const SQL_INTEGER: SQLSMALLINT = 4;
const TEXT_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const ID_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NAME_WIDTH: usize = 32;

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

fn statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(return_code, "alloc STMT");
    stmt
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes pass by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, value: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, 0) }
}

fn get_ulen(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLULEN) {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is SQLULEN
    // wide.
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

fn exec_query(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = TEXT_QUERY.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn static_cursor(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
}

fn writable(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
}

fn variable_bookmarks(stmt: SQLHSTMT) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
}

fn rowset(stmt: SQLHSTMT, size: usize) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, size as isize),
        SQL_SUCCESS
    );
}

fn bulk(stmt: SQLHSTMT, operation: SQLUSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLBulkOperations(stmt, operation) }
}

fn set_pos(
    stmt: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the call has no out pointers.
    unsafe { SQLSetPos(stmt, row_number, operation, lock_type) }
}

fn bind_column(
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

fn bind_bookmark(stmt: SQLHSTMT, target: *mut u64, indicator: *mut SQLLEN) -> SQLRETURN {
    bind_column(stmt, 0, SQL_C_VARBOOKMARK, target.cast(), 8, indicator)
}

fn bind_text(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target: &mut [u8],
    indicator: &mut [SQLLEN],
) -> SQLRETURN {
    bind_column(
        stmt,
        column,
        SQL_C_CHAR,
        target.as_mut_ptr().cast(),
        NAME_WIDTH as SQLLEN,
        indicator.as_mut_ptr(),
    )
}

fn text_at(buffer: &[u8], index: usize) -> String {
    let start = index * NAME_WIDTH;
    let slice = &buffer[start..start + NAME_WIDTH];
    let end = slice
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).into_owned()
}

/// A static text cursor with variable bookmarks, rowset size `size`, rowset
/// size 2 status/rows-fetched pointers, and bound bookmark + text columns.
struct Cursor {
    stmt: SQLHSTMT,
    size: usize,
    rows: Vec<u8>,
    ind: Vec<SQLLEN>,
    bookmarks: Vec<u64>,
    bookmark_ind: Vec<SQLLEN>,
    status: Vec<SQLUSMALLINT>,
    fetched: SQLULEN,
}

impl Cursor {
    fn new(dbc: SQLHDBC, size: usize) -> Box<Self> {
        let stmt = statement(dbc);
        static_cursor(stmt);
        variable_bookmarks(stmt);
        rowset(stmt, size);
        let mut cursor = Box::new(Self {
            stmt,
            size,
            rows: vec![0u8; NAME_WIDTH * size],
            ind: vec![0; size],
            bookmarks: vec![0; size],
            bookmark_ind: vec![0; size],
            status: vec![0; size],
            fetched: 99,
        });
        assert_eq!(
            bind_bookmark(
                stmt,
                cursor.bookmarks.as_mut_ptr(),
                cursor.bookmark_ind.as_mut_ptr()
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_text(stmt, 1, &mut cursor.rows, &mut cursor.ind),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                cursor.status.as_mut_ptr().cast()
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                std::ptr::addr_of_mut!(cursor.fetched).cast()
            ),
            SQL_SUCCESS
        );
        cursor
    }

    fn teardown(&self, env: SQLHENV, dbc: SQLHDBC) {
        if free_handle(SQL_HANDLE_STMT, self.stmt) == SQL_SUCCESS {
            expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
            expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
        }
    }

    fn execute(&mut self) {
        assert_eq!(
            exec_query(self.stmt),
            SQL_SUCCESS,
            "execute: {}",
            diagnostics(SQL_HANDLE_STMT, self.stmt)
        );
    }

    fn fetch_first(&mut self) {
        assert_eq!(
            fetch_scroll(self.stmt, SQL_FETCH_FIRST, 0),
            SQL_SUCCESS,
            "fetch first: {}",
            diagnostics(SQL_HANDLE_STMT, self.stmt)
        );
    }

    fn rows(&self) -> Vec<String> {
        (0..self.size)
            .map(|index| text_at(&self.rows, index))
            .collect()
    }

    fn set_bookmarks(&mut self, values: &[u64]) {
        self.bookmarks.fill(0);
        self.bookmark_ind.fill(0);
        for (slot, value) in self.bookmarks.iter_mut().zip(values) {
            *slot = *value;
        }
        for (slot, value) in self.bookmark_ind.iter_mut().zip(values) {
            *slot = if *value == 0 { SQL_NULL_DATA } else { 8 };
        }
    }
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;

fn diag_row_number(stmt: SQLHSTMT, record: SQLSMALLINT) -> SQLLEN {
    let mut value: SQLLEN = 0;
    // SAFETY: the statement handle is live and the cell is SQLLEN wide.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            record,
            SQL_DIAG_ROW_NUMBER,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "diag row number");
    value
}

#[test]
fn bulk_operations_handle_and_connection_validation() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Null handle.
    assert_eq!(bulk(std::ptr::null_mut(), SQL_ADD), SQL_INVALID_HANDLE);

    // Disconnected connection invalidates the statement (ADR 0045 D1).
    let stale = statement(dbc);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(bulk(stale, SQL_FETCH_BY_BOOKMARK), SQL_INVALID_HANDLE);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stale), SQL_INVALID_HANDLE);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_need_data_gate_is_hy010() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    let mut query = b"select cast(null as int) as nullable_value where 1 = ?\0".to_vec();
    assert_eq!(prepare(stmt, Some(query.as_mut_slice()), NTS), SQL_SUCCESS);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt), SQL_NEED_DATA);
    assert_eq!(bulk(stmt, SQL_ADD), SQL_ERROR);
    expect_state(stmt, "HY010", "bulk in need data");
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(put_data(stmt, Some(b"1"), 1), SQL_SUCCESS);
    assert_eq!(param_data(stmt).0, SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_not_executed_is_hy010() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    for prepared in [false, true] {
        let stmt = statement(dbc);
        if prepared {
            let mut query = TEXT_QUERY.to_vec();
            assert_eq!(prepare(stmt, Some(query.as_mut_slice()), NTS), SQL_SUCCESS);
        }
        assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
        expect_state(stmt, "HY010", "not executed");
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_executed_without_open_cursor_is_24000() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    // Non-query execute.
    let stmt = statement(dbc);
    let mut dml = b"delete from row_count_temp where id = 99\0".to_vec();
    assert!(matches!(
        exec_direct(stmt, Some(dml.as_mut_slice()), NTS),
        SQL_SUCCESS | SQL_NO_DATA
    ));
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(stmt, "24000", "non-query");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Query after SQLCloseCursor.
    let stmt = statement(dbc);
    static_cursor(stmt);
    variable_bookmarks(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(stmt, "24000", "closed cursor");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Query after SQLFreeStmt(SQL_CLOSE).
    let stmt = statement(dbc);
    static_cursor(stmt);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(stmt, "24000", "freed close");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_invalid_operation_is_hy092() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(bulk(stmt, 99), SQL_ERROR);
    expect_state(stmt, "HY092", "operation 99 forward-only");
    // Valid operations on the forward-only cursor pass step 4 and fail at
    // step 5 with HYC00.
    for operation in [SQL_ADD, 5, 6, SQL_FETCH_BY_BOOKMARK] {
        assert_eq!(bulk(stmt, operation), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "forward-only operation");
    }
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_forward_only_is_hyc00() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    for operation in [SQL_ADD, 5, 6, SQL_FETCH_BY_BOOKMARK] {
        assert_eq!(bulk(stmt, operation), SQL_ERROR);
        expect_state(stmt, "HYC00", "forward-only");
    }
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_without_capability_is_hyc00() {
    for mode in ["default", "set-pos"] {
        let sidecar = mock();
        sidecar.set_mode(mode);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        cursor.execute();
        cursor.fetch_first();
        for operation in [SQL_ADD, 5, 6, SQL_FETCH_BY_BOOKMARK] {
            assert_eq!(bulk(cursor.stmt, operation), SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, cursor.stmt, "HYC00", "no bulk capability");
        }
        assert!(
            !sidecar
                .reported()
                .lines()
                .any(|line| line == "request bulk"),
            "mode {mode} must not receive a bulk request"
        );
        cursor.teardown(env, dbc);
    }
}

#[test]
fn bulk_operations_read_only_writes_are_hy092_fetch_allowed() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    cursor.execute();
    cursor.fetch_first();
    for operation in [SQL_ADD, 5, 6] {
        assert_eq!(bulk(cursor.stmt, operation), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, cursor.stmt, "HY092", "read-only write");
    }
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_by_bookmark_requires_bookmarks_and_column_zero() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    // Bookmarks off.
    let mut cursor = Cursor::new(dbc, 2);
    // Cursor::new turns bookmarks on; revert to off and unbind column 0.
    assert_eq!(
        set_attribute(cursor.stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            cursor.stmt,
            0,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut()
        ),
        SQL_SUCCESS
    );
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    for operation in [5, 6, SQL_FETCH_BY_BOOKMARK] {
        assert_eq!(bulk(cursor.stmt, operation), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, cursor.stmt, "HY092", "bookmarks off");
    }
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    cursor.teardown(env, dbc);

    // Bookmarks on, column 0 unbound.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    assert_eq!(
        bind_column(
            cursor.stmt,
            0,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut()
        ),
        SQL_SUCCESS
    );
    cursor.execute();
    cursor.fetch_first();
    for operation in [5, 6, SQL_FETCH_BY_BOOKMARK] {
        assert_eq!(bulk(cursor.stmt, operation), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, cursor.stmt, "HY092", "column zero unbound");
    }
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_bound_column_past_result_is_07009() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    let mut extra = [0u8; NAME_WIDTH];
    let mut extra_ind = [0 as SQLLEN; 2];
    assert_eq!(
        bind_text(cursor.stmt, 2, &mut extra, &mut extra_ind),
        SQL_SUCCESS
    );
    writable(cursor.stmt);
    cursor.execute();
    cursor.status.fill(SQL_ROW_NOROW);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_ERROR);
    expect_state(cursor.stmt, "07009", "bound column past result");
    assert_eq!(cursor.status, [SQL_ROW_NOROW, SQL_ROW_NOROW]);
    // The whole-call validation error leaves bulk_position_undefined unset;
    // SQLSetPos reports the no-positioned-rowset error, not HY109.
    assert_eq!(
        set_pos(
            cursor.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(cursor.stmt, "24000", "position after rejected ADD");
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_update_no_updatable_bound_column_is_21s02() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    assert_eq!(
        bind_column(
            cursor.stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut()
        ),
        SQL_SUCCESS
    );
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(cursor.stmt, 5), SQL_ERROR);
    expect_state(cursor.stmt, "21S02", "no updatable columns");
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_update_all_ignored_columns_is_per_row_21s02() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2]);
    cursor.ind.fill(SQL_COLUMN_IGNORE);
    assert_eq!(bulk(cursor.stmt, 5), SQL_ERROR);
    assert_eq!(cursor.status, [SQL_ROW_ERROR, SQL_ROW_ERROR]);
    assert_eq!(cursor.fetched, 2);
    expect_state(cursor.stmt, "21S02", "all ignored");
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_value_rules_are_per_row() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 3);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2, 3]);
    // Row 1 good, row 2 negative length HY090, row 3 data-at-execution enters
    // the column data-at-execution flow.
    cursor.ind[0] = 4;
    cursor.ind[1] = -5;
    cursor.ind[2] = SQL_LEN_DATA_AT_EXEC_OFFSET - 1;
    cursor.rows[..4].copy_from_slice(b"Amy\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Bad\0");
    cursor.rows[NAME_WIDTH * 2..NAME_WIDTH * 2 + 4].copy_from_slice(b"Dae\0");
    let before = bulk_requests(&sidecar);
    assert_eq!(bulk(cursor.stmt, 5), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize + NAME_WIDTH * 2);
    assert_eq!(put_data(cursor.stmt, Some(b"Dae"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before + 1);
    assert_eq!(cursor.status[0], SQL_ROW_UPDATED);
    assert_eq!(cursor.status[1], SQL_ROW_ERROR);
    assert_eq!(cursor.status[2], SQL_ROW_UPDATED);
    expect_state(cursor.stmt, "HY090", "negative length row");
    cursor.teardown(env, dbc);
}

#[test]
fn sql_column_ignore_uses_the_sqlext_value() {
    // sqlext.h: SQL_IGNORE (-6), SQL_COLUMN_IGNORE SQL_IGNORE; SQL_NTS is -3.
    assert_eq!(SQL_COLUMN_IGNORE, -6);
    assert_eq!(SQL_NTS, -3);
}

#[test]
fn bulk_operations_nts_reads_nul_terminated_text() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1]);
    cursor.ind[0] = NTS as SQLLEN;
    cursor.rows[..4].copy_from_slice(b"Amy\0");
    assert_eq!(bulk(cursor.stmt, SQL_UPDATE_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_UPDATED]);
    assert_eq!(cursor.fetched, 1);

    cursor.set_bookmarks(&[1]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Amy"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_nts_reads_nul_terminated_wide_text() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 1);
    let mut bookmarks = [0u64];
    let mut bookmark_ind = [0 as SQLLEN];
    assert_eq!(
        bind_bookmark(stmt, bookmarks.as_mut_ptr(), bookmark_ind.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut data = [0u16; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_WCHAR,
            data.as_mut_ptr().cast(),
            std::mem::size_of_val(&data) as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW];
    let mut fetched: SQLULEN = 0;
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
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    let text: Vec<u16> = "Amy\0".encode_utf16().collect();
    data[..text.len()].copy_from_slice(&text);
    indicator = NTS as SQLLEN;
    assert_eq!(
        bulk(stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);
    assert_eq!(fetched, 1);

    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    data.fill(0);
    indicator = 0;
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    let end = data
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(data.len());
    assert_eq!(String::from_utf16(&data[..end]).unwrap(), "Amy");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_nts_reads_nul_terminated_binary() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 1);
    let mut bookmarks = [0u64];
    let mut bookmark_ind = [0 as SQLLEN];
    assert_eq!(
        bind_bookmark(stmt, bookmarks.as_mut_ptr(), bookmark_ind.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut data = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_BINARY,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW];
    let mut fetched: SQLULEN = 0;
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
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    data[..4].copy_from_slice(b"Amy\0");
    indicator = NTS as SQLLEN;
    assert_eq!(
        bulk(stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);
    assert_eq!(fetched, 1);

    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    data.fill(0);
    indicator = 0;
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    // The result column is SQL_WVARCHAR, so its binary image is UTF-16LE.
    assert_eq!(indicator, 6);
    assert_eq!(&data[..6], &[b'A', 0, b'm', 0, b'y', 0]);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_nts_on_fixed_target_is_per_row_hy090() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 1);
    let mut bookmarks = [0u64];
    let mut bookmark_ind = [0 as SQLLEN];
    assert_eq!(
        bind_bookmark(stmt, bookmarks.as_mut_ptr(), bookmark_ind.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut data = [0i32; 1];
    let mut indicator = [0 as SQLLEN];
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            indicator.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW];
    let mut fetched: SQLULEN = 0;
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
    let mut query = ID_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(data, [1]);
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    indicator[0] = NTS as SQLLEN;
    assert_eq!(bulk(stmt, SQL_UPDATE_BY_BOOKMARK), SQL_ERROR);
    assert_eq!(status, [SQL_ROW_ERROR]);
    assert_eq!(fetched, 1);
    expect_state(stmt, "HY090", "SQL_NTS on a fixed C target");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_null_data_pointer_is_hy009() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 1);
    let mut bookmarks = [0u64];
    let mut bookmark_ind = [0 as SQLLEN];
    assert_eq!(
        bind_bookmark(stmt, bookmarks.as_mut_ptr(), bookmark_ind.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            NAME_WIDTH as SQLLEN,
            &mut indicator
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    indicator = 4;
    assert_eq!(bulk(stmt, SQL_UPDATE_BY_BOOKMARK), SQL_ERROR);
    expect_state(stmt, "HY009", "null data pointer");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_add_inserts_rows_and_assigns_bookmarks() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.rows.fill(0);
    cursor.rows[..5].copy_from_slice(b"Gina\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 5].copy_from_slice(b"Hank\0");
    cursor.ind.fill(4);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 2);
    assert_eq!(cursor.bookmarks, [7, 8]);
    assert_eq!(cursor.bookmark_ind, [8, 8]);

    cursor.set_bookmarks(&[7, 8]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(
        cursor.rows(),
        ["Gina", "Hank"],
        "indicators {:?}",
        cursor.ind
    );

    // The static fetch order is unchanged.
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_LAST, 0), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Eve", "Frank"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_before_fetch_succeeds() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.rows.fill(0);
    cursor.rows[..4].copy_from_slice(b"Ida\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 3].copy_from_slice(b"Jo\0");
    cursor.ind.fill(3);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 2);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_fixed_bookmarks_no_write_back() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    let mut bookmarks = [123u32, 456u32];
    let mut bookmark_ind = [0 as SQLLEN; 2];
    assert_eq!(
        bind_column(
            stmt,
            0,
            SQL_C_BOOKMARK,
            bookmarks.as_mut_ptr().cast(),
            4,
            bookmark_ind.as_mut_ptr()
        ),
        SQL_SUCCESS
    );
    let mut rows = vec![0u8; NAME_WIDTH * 2];
    let mut ind = vec![0 as SQLLEN; 2];
    assert_eq!(bind_text(stmt, 1, &mut rows, &mut ind), SQL_SUCCESS);
    rowset(stmt, 2);
    let mut status = [0 as SQLUSMALLINT; 2];
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast()
        ),
        SQL_SUCCESS
    );
    cursor_execute(stmt);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    bookmarks = [123, 456];
    bookmark_ind = [0, 0];
    rows.fill(0);
    rows[..4].copy_from_slice(b"Kim\0");
    rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Lee\0");
    ind.fill(3);
    assert_eq!(bulk(stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(fetched, 2);
    assert_eq!(bookmarks, [123, 456]);
    assert_eq!(bookmark_ind, [0, 0]);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Variable mode keeps the bind-time eight-byte rule.
    let stmt = statement(dbc);
    static_cursor(stmt);
    variable_bookmarks(stmt);
    let mut bookmark: u64 = 0;
    let mut bookmark_ind: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            0,
            SQL_C_VARBOOKMARK,
            std::ptr::addr_of_mut!(bookmark).cast(),
            4,
            &mut bookmark_ind
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "variable bookmark width");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn cursor_execute(stmt: SQLHSTMT) {
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn bulk_operations_add_ignored_columns_inserts_defaults() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.ind.fill(SQL_COLUMN_IGNORE);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 2);
    assert_eq!(cursor.bookmarks, [7, 8]);

    cursor.set_bookmarks(&[7, 8]);
    cursor.rows.fill(b'X');
    cursor.ind.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.ind, [SQL_NULL_DATA, SQL_NULL_DATA]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_column_zero_unbound_succeeds() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    assert_eq!(
        bind_column(
            cursor.stmt,
            0,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut()
        ),
        SQL_SUCCESS
    );
    cursor.execute();
    cursor.fetch_first();
    cursor.rows[..4].copy_from_slice(b"Ned\0");
    cursor.ind.fill(3);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 1);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_per_row_and_whole_call_failures() {
    // One of two rows fails: SWI, [ERROR, ADDED], diagnostic row number.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "1");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_SQLSTATE", "HY000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        cursor.rows.fill(0);
        cursor.rows[..5].copy_from_slice(b"Gina\0");
        cursor.rows[NAME_WIDTH..NAME_WIDTH + 5].copy_from_slice(b"Hank\0");
        cursor.ind.fill(4);
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS_WITH_INFO);
        assert_eq!(cursor.status, [SQL_ROW_ERROR, SQL_ROW_ADDED]);
        assert_eq!(cursor.fetched, 2);
        expect_state(cursor.stmt, "HY000", "partial ADD");
        assert_eq!(diag_row_number(cursor.stmt, 1), 1);
        cursor.teardown(env, dbc);
    }

    // All rows fail and N = 1 fail are SQL_ERROR.
    for rowset_size in [2usize, 1] {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, rowset_size);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        cursor.ind.fill(3);
        cursor.rows.fill(0);
        cursor.rows[..2].copy_from_slice(b"A\0");
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_ERROR);
        assert_eq!(cursor.status, vec![SQL_ROW_ERROR; rowset_size]);
        assert_eq!(cursor.fetched, rowset_size);
        expect_state(cursor.stmt, "HY000", "all ADD failures");
        cursor.teardown(env, dbc);
    }

    // Whole-request failure: SQL_ERROR, buffers undefined, row number
    // unchanged, flag set.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_WHOLE_FAIL", "1");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        let (_, before_row_number) = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER);
        cursor.status.fill(SQL_ROW_NOROW);
        cursor.rows.fill(0);
        cursor.ind.fill(3);
        assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
        expect_state(cursor.stmt, "HY000", "whole failure");
        assert_eq!(cursor.status, [SQL_ROW_NOROW, SQL_ROW_NOROW]);
        assert_eq!(
            get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1,
            before_row_number
        );
        assert_eq!(
            set_pos(
                cursor.stmt,
                1,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_state(cursor.stmt, "HY109", "flag after whole failure");
        cursor.teardown(env, dbc);
    }
}

#[test]
fn bulk_operations_update_by_bookmark_updates_rows() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2]);
    cursor.rows.fill(0);
    cursor.rows[..4].copy_from_slice(b"Zoe\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 5].copy_from_slice(b"Yuri\0");
    cursor.ind.fill(4);
    assert_eq!(bulk(cursor.stmt, 5), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(cursor.fetched, 2);

    cursor.set_bookmarks(&[1, 2]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Zoe", "Yuri"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_update_refresh_and_delete_set_fetch_marks() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);

    // SQL_UPDATE_BY_BOOKMARK on row 2 alone: the call reports UPDATED, and the
    // next fetch reports it once with the current cells.
    rowset(cursor.stmt, 1);
    cursor.set_bookmarks(&[2]);
    cursor.rows[..5].copy_from_slice(b"Yuri\0");
    cursor.ind[0] = 4;
    assert_eq!(
        bulk(cursor.stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_UPDATED);
    assert_eq!(cursor.fetched, 1);
    rowset(cursor.stmt, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
    assert_eq!(cursor.rows(), ["Alice", "Yuri"]);

    // The fetch that reported SQL_ROW_UPDATED consumed the mark.
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Yuri"]);

    // SQL_FETCH_BY_BOOKMARK refreshes row 2 and clears the updated mark
    // without an intervening fetch.
    rowset(cursor.stmt, 1);
    cursor.set_bookmarks(&[2]);
    cursor.rows[..4].copy_from_slice(b"Zoe\0");
    cursor.ind[0] = 4;
    assert_eq!(
        bulk(cursor.stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_UPDATED);
    cursor.set_bookmarks(&[2]);
    cursor.rows[..4].copy_from_slice(b"Zoe\0");
    cursor.ind[0] = 4;
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_SUCCESS);
    assert_eq!(cursor.fetched, 1);
    assert_eq!(text_at(&cursor.rows, 0), "Zoe");
    rowset(cursor.stmt, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Zoe"]);

    // SQL_DELETE_BY_BOOKMARK marks row 1 deleted; the later fetch reports it
    // with the row's buffer untouched, and the deleted mark persists.
    rowset(cursor.stmt, 1);
    cursor.set_bookmarks(&[1]);
    assert_eq!(
        bulk(cursor.stmt, SQL_DELETE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_DELETED);
    assert_eq!(cursor.fetched, 1);
    rowset(cursor.stmt, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_DELETED, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["", "Zoe"]);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_DELETED, SQL_ROW_SUCCESS]);
    cursor.teardown(env, dbc);
}

#[test]
fn set_pos_multirow_update_and_refresh_set_fetch_marks() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);

    // Multirow SQL_UPDATE marks both rows; the next fetch reports UPDATED
    // once and the following fetch reports the new status.
    cursor.rows[..4].copy_from_slice(b"Amy\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Ben\0");
    cursor.ind.fill(3);
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(cursor.fetched, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(cursor.rows(), ["Amy", "Ben"]);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Amy", "Ben"]);

    // Multirow SQL_REFRESH clears the updated marks without an intervening
    // fetch.
    cursor.rows[..4].copy_from_slice(b"Ann\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Bea\0");
    cursor.ind.fill(3);
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.fetched, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Ann", "Bea"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_fetch_and_refresh_conversion_error_clears_updated_mark() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);

    // SQL_FETCH_BY_BOOKMARK fails converting the text row into a numeric
    // target (22018): status SQL_ROW_ERROR, and the updated mark is consumed.
    rowset(cursor.stmt, 1);
    cursor.set_bookmarks(&[2]);
    cursor.rows[..5].copy_from_slice(b"Yuri\0");
    cursor.ind[0] = 4;
    assert_eq!(
        bulk(cursor.stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_UPDATED);
    let mut number = [0i32; 1];
    let mut number_ind = [0 as SQLLEN; 1];
    assert_eq!(
        bind_column(
            cursor.stmt,
            1,
            SQL_C_SLONG,
            number.as_mut_ptr().cast(),
            0,
            number_ind.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    cursor.set_bookmarks(&[2]);
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_ERROR,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_ERROR);
    assert_eq!(cursor.fetched, 1);
    expect_state(
        cursor.stmt,
        "22018",
        "numeric conversion of text on bulk fetch",
    );
    assert_eq!(
        bind_text(cursor.stmt, 1, &mut cursor.rows, &mut cursor.ind),
        SQL_SUCCESS
    );
    rowset(cursor.stmt, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Yuri"]);

    // Multirow SQL_REFRESH fails converting both rows: status SQL_ROW_ERROR
    // for each row, and the next fetch reports SQL_ROW_SUCCESS for both.
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    let mut numbers = [0i32; 2];
    let mut number_inds = [0 as SQLLEN; 2];
    assert_eq!(
        bind_column(
            cursor.stmt,
            1,
            SQL_C_SLONG,
            numbers.as_mut_ptr().cast(),
            0,
            number_inds.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_ERROR, SQL_ROW_ERROR]);
    assert_eq!(cursor.fetched, 2);
    expect_state(
        cursor.stmt,
        "22018",
        "numeric conversion of text on multirow refresh",
    );
    assert_eq!(
        bind_text(cursor.stmt, 1, &mut cursor.rows, &mut cursor.ind),
        SQL_SUCCESS
    );
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Yuri"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_fetch_and_refresh_truncation_warning_clears_updated_mark() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);

    // SQL_FETCH_BY_BOOKMARK truncates "Yuri" into a 4-byte buffer (01004):
    // status SQL_ROW_SUCCESS_WITH_INFO, and the updated mark is consumed.
    rowset(cursor.stmt, 1);
    cursor.set_bookmarks(&[2]);
    cursor.rows[..5].copy_from_slice(b"Yuri\0");
    cursor.ind[0] = 4;
    assert_eq!(
        bulk(cursor.stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_UPDATED);
    let mut short = [0u8; 4];
    let mut short_ind = [0 as SQLLEN; 1];
    assert_eq!(
        bind_column(
            cursor.stmt,
            1,
            SQL_C_CHAR,
            short.as_mut_ptr().cast(),
            4,
            short_ind.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    cursor.set_bookmarks(&[2]);
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status[0], SQL_ROW_SUCCESS_WITH_INFO);
    assert_eq!(cursor.fetched, 1);
    expect_state(cursor.stmt, "01004", "truncation on bulk fetch");
    assert_eq!(
        bind_text(cursor.stmt, 1, &mut cursor.rows, &mut cursor.ind),
        SQL_SUCCESS
    );
    rowset(cursor.stmt, 2);
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Yuri"]);

    // Multirow SQL_REFRESH truncates row 1 ("Alice") into the 4-byte buffer
    // while row 2 ("Bob") fits: status SUCCESS_WITH_INFO then SUCCESS, and the
    // next fetch reports SQL_ROW_SUCCESS for both rows.
    cursor.rows[..6].copy_from_slice(b"Alice\0");
    cursor.ind[0] = 5;
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Bob\0");
    cursor.ind[1] = 3;
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    let mut short_rows = [0u8; 8];
    let mut short_inds = [0 as SQLLEN; 2];
    assert_eq!(
        bind_column(
            cursor.stmt,
            1,
            SQL_C_CHAR,
            short_rows.as_mut_ptr().cast(),
            4,
            short_inds.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS_WITH_INFO, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.fetched, 2);
    expect_state(cursor.stmt, "01004", "truncation on multirow refresh");
    assert_eq!(
        bind_text(cursor.stmt, 1, &mut cursor.rows, &mut cursor.ind),
        SQL_SUCCESS
    );
    cursor.rows.fill(0);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 1),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_delete_by_bookmark_deletes_rows() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1]);
    assert_eq!(bulk(cursor.stmt, 6), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_DELETED]);
    assert_eq!(cursor.fetched, 1);

    cursor.set_bookmarks(&[1]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    assert_eq!(cursor.status, [SQL_ROW_ERROR]);
    expect_state(cursor.stmt, "HY109", "fetch deleted bookmark");
    // A fresh execute still sees the row gone in the mock's snapshot
    // approximation is checked by the Rust sample; the mock keeps its
    // snapshot row set per query.
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_fetch_by_bookmark_reads_rows() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.fetched, 2);
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(cursor.bookmarks, [1, 2]);
    cursor.teardown(env, dbc);

    // N = 1 writes rows fetched 1.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[2]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.fetched, 1);
    assert_eq!(cursor.rows(), ["Bob"]);
    assert_eq!(cursor.bookmarks, [2]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_fetch_by_bookmark_warning_is_success_with_info() {
    // One row warns.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_WARN_ROW", "1");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        cursor.execute();
        cursor.fetch_first();
        cursor.set_bookmarks(&[1, 2]);
        let warning_code = bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK);
        assert_eq!(
            warning_code,
            SQL_SUCCESS_WITH_INFO,
            "diag {}; report {}",
            diagnostics(SQL_HANDLE_STMT, cursor.stmt),
            sidecar.reported()
        );
        assert_eq!(cursor.status, [SQL_ROW_SUCCESS_WITH_INFO, SQL_ROW_SUCCESS]);
        assert_eq!(cursor.fetched, 2);
        // A null status pointer still reports the warning.
        assert_eq!(
            set_pointer(cursor.stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        cursor.set_bookmarks(&[1, 2]);
        assert_eq!(
            bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
            SQL_SUCCESS_WITH_INFO
        );
        cursor.teardown(env, dbc);
    }

    // All rows warn and N = 1 warns are SQL_SUCCESS_WITH_INFO.
    for rowset_size in [2usize, 1] {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_WARN_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, rowset_size);
        cursor.execute();
        cursor.fetch_first();
        let bookmarks: Vec<u64> = (1..=rowset_size as u64).collect();
        cursor.set_bookmarks(&bookmarks);
        assert_eq!(
            bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(cursor.status, vec![SQL_ROW_SUCCESS_WITH_INFO; rowset_size]);
        assert_eq!(cursor.fetched, rowset_size);
        cursor.teardown(env, dbc);
    }
}

#[test]
fn bulk_operations_bookmark_validation() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    // Zero, NULL, and out-of-range bookmarks are per-row HY111.
    let mut cursor = Cursor::new(dbc, 3);
    cursor.execute();
    cursor.fetch_first();
    cursor.bookmarks.copy_from_slice(&[0, 1, 99]);
    cursor.bookmark_ind.copy_from_slice(&[8, SQL_NULL_DATA, 8]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    assert_eq!(cursor.status, [SQL_ROW_ERROR; 3]);
    assert_eq!(cursor.fetched, 3);
    expect_state(cursor.stmt, "HY111", "invalid bookmarks");
    cursor.teardown(env, dbc);

    // A deleted bookmark is HY109; an inserted bookmark works for fetch,
    // update, and delete by bookmark.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1]);
    assert_eq!(bulk(cursor.stmt, 6), SQL_SUCCESS);
    cursor.set_bookmarks(&[1]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(cursor.stmt, "HY109", "deleted bookmark");

    // ADD an inserted row and address it by bookmark.
    cursor.set_bookmarks(&[0]);
    cursor.rows.fill(0);
    cursor.rows[..4].copy_from_slice(b"New\0");
    cursor.ind.fill(3);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.bookmarks, [7]);
    cursor.set_bookmarks(&[7]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["New"]);

    // SQLFetchScroll(SQL_FETCH_BOOKMARK) rejects the inserted bookmark.
    let mut inserted_bookmark: u64 = 7;
    assert_eq!(
        set_pointer(
            cursor.stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            std::ptr::addr_of_mut!(inserted_bookmark).cast()
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_BOOKMARK, 0), SQL_ERROR);
    expect_state(cursor.stmt, "HY111", "fetch scroll inserted bookmark");

    // Update and delete the inserted row by bookmark.
    cursor.set_bookmarks(&[7]);
    cursor.rows.fill(0);
    cursor.rows[..6].copy_from_slice(b"Newer\0");
    cursor.ind.fill(5);
    assert_eq!(bulk(cursor.stmt, 5), SQL_SUCCESS);
    cursor.set_bookmarks(&[7]);
    cursor.rows.fill(0);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Newer"]);
    cursor.set_bookmarks(&[7]);
    assert_eq!(bulk(cursor.stmt, 6), SQL_SUCCESS);
    cursor.set_bookmarks(&[7]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(cursor.stmt, "HY109", "deleted inserted bookmark");
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_partial_failure_return_code_and_rows_fetched() {
    // One good, one bad: SWI, [SUCCESS, ERROR], rows fetched 2; null pointers
    // are accepted.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "2");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        cursor.execute();
        cursor.fetch_first();
        cursor.set_bookmarks(&[1, 2]);
        assert_eq!(
            bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(cursor.status, [SQL_ROW_SUCCESS, SQL_ROW_ERROR]);
        assert_eq!(cursor.fetched, 2);

        // A null rows-fetched pointer writes nothing.
        cursor.fetched = 77;
        assert_eq!(
            set_pointer(cursor.stmt, SQL_ATTR_ROWS_FETCHED_PTR, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        cursor.set_bookmarks(&[1, 2]);
        assert_eq!(
            bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(cursor.fetched, 77);
        // A null status pointer is accepted.
        assert_eq!(
            set_pointer(cursor.stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        cursor.set_bookmarks(&[1, 2]);
        assert_eq!(
            bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
            SQL_SUCCESS_WITH_INFO
        );
        cursor.teardown(env, dbc);
    }

    // All bad and N = 1 bad are SQL_ERROR.
    for rowset_size in [2usize, 1] {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, rowset_size);
        cursor.execute();
        cursor.fetch_first();
        let bookmarks: Vec<u64> = (1..=rowset_size as u64).collect();
        cursor.set_bookmarks(&bookmarks);
        assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
        assert_eq!(cursor.status, vec![SQL_ROW_ERROR; rowset_size]);
        assert_eq!(cursor.fetched, rowset_size);
        cursor.teardown(env, dbc);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RowSlot {
    bookmark: u64,
    bookmark_ind: SQLLEN,
    text: [u8; NAME_WIDTH],
    text_ind: SQLLEN,
    _padding: [u8; 8],
}

impl RowSlot {
    fn text(&self) -> String {
        let end = self
            .text
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(self.text.len());
        String::from_utf8_lossy(&self.text[..end]).into_owned()
    }
}

#[test]
fn bulk_operations_row_wise_and_column_wise_binding() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 2);
    let mut slots = [RowSlot {
        bookmark: 0,
        bookmark_ind: 0,
        text: [0; NAME_WIDTH],
        text_ind: 0,
        _padding: [0; 8],
    }; 3];
    let stride = std::mem::size_of::<RowSlot>() as isize;
    assert_eq!(stride, 64);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, stride),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            0,
            SQL_C_VARBOOKMARK,
            std::ptr::addr_of_mut!(slots[0].bookmark).cast(),
            8,
            std::ptr::addr_of_mut!(slots[0].bookmark_ind),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::addr_of_mut!(slots[0].text).cast(),
            NAME_WIDTH as SQLLEN,
            std::ptr::addr_of_mut!(slots[0].text_ind),
        ),
        SQL_SUCCESS
    );
    let mut status = [0 as SQLUSMALLINT; 2];
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast()
        ),
        SQL_SUCCESS
    );
    let mut offset: isize = 0;
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_BIND_OFFSET_PTR,
            std::ptr::addr_of_mut!(offset).cast()
        ),
        SQL_SUCCESS
    );
    cursor_execute(stmt);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(slots[0].text(), "Alice");
    assert_eq!(slots[1].text(), "Bob");
    assert_eq!(slots[0].bookmark, 1);
    assert_eq!(slots[1].bookmark, 2);

    // ADD writes stride-chosen elements and bookmark write-back.
    slots[0].text.fill(0);
    slots[1].text.fill(0);
    slots[0].text[..3].copy_from_slice(b"Al\0");
    slots[1].text[..3].copy_from_slice(b"Bo\0");
    slots[0].text_ind = 2;
    slots[1].text_ind = 2;
    assert_eq!(bulk(stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(fetched, 2);
    assert_eq!(slots[0].bookmark, 7);
    assert_eq!(slots[1].bookmark, 8);

    // UPDATE_BY_BOOKMARK reads the row-wise bound values at the bookmarks.
    slots[0].text.fill(0);
    slots[1].text.fill(0);
    slots[0].text[..4].copy_from_slice(b"Zed\0");
    slots[1].text[..4].copy_from_slice(b"Yed\0");
    slots[0].text_ind = 3;
    slots[1].text_ind = 3;
    assert_eq!(bulk(stmt, 5), SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);

    // A non-zero bind offset selects element index 1 as row zero.
    offset = stride;
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(slots[1].text(), "Alice");
    assert_eq!(slots[2].text(), "Bob");
    assert_eq!(slots[1].bookmark, 1);
    assert_eq!(slots[2].bookmark, 2);
    offset = 0;
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn bulk_operations_cursor_position_undefined_lifecycle() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1, 2]);

    // A wire-reaching bulk call sets the flag; SQLSetPos reports HY109 for
    // every operation, including SQL_ADD.
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    for (row_number, operation) in [
        (1, SQL_POSITION),
        (1, SQL_REFRESH),
        (1, SQL_UPDATE),
        (1, SQL_DELETE),
        (0, SQL_ADD),
    ] {
        assert_eq!(
            set_pos(
                cursor.stmt,
                row_number,
                operation,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_state(cursor.stmt, "HY109", "set pos after bulk");
    }
    // A second bulk call is allowed and keeps the flag set.
    cursor.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            cursor.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(cursor.stmt, "HY109", "flag stays set");

    // A pre-request validation failure leaves SQLSetPos usable.
    assert_eq!(free_handle(SQL_HANDLE_STMT, cursor.stmt), SQL_SUCCESS);
    let mut fresh = Cursor::new(dbc, 2);
    writable(fresh.stmt);
    fresh.execute();
    fresh.fetch_first();
    assert_eq!(bulk(fresh.stmt, 99), SQL_ERROR);
    expect_state(fresh.stmt, "HY092", "invalid operation");
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );

    // SQLFetchScroll clears it (including SQL_NO_DATA).
    fresh.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_LAST, 0), SQL_SUCCESS);
    fresh.set_bookmarks(&[1, 1]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_NEXT, 0), SQL_NO_DATA);
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(fresh.stmt, "24000", "flag cleared by NO_DATA fetch");

    // SQLCloseCursor, SQLFreeStmt(SQL_CLOSE), and SQLFetch clear it.
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    fresh.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(close_cursor(fresh.stmt), SQL_SUCCESS);
    cursor_execute(fresh.stmt);
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );

    fresh.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(free_stmt(fresh.stmt, SQL_CLOSE), SQL_SUCCESS);
    cursor_execute(fresh.stmt);
    assert_eq!(fetch_scroll(fresh.stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );

    fresh.set_bookmarks(&[1, 2]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    let fetched_code = fetch(fresh.stmt);
    assert!(matches!(fetched_code, SQL_SUCCESS | SQL_NO_DATA));
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_SUCCESS
    );

    // An all-fail wire reply still sets the flag.
    fresh.set_bookmarks(&[99, 99]);
    assert_eq!(bulk(fresh.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    assert_eq!(
        set_pos(
            fresh.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(fresh.stmt, "HY109", "flag after all-fail reply");
    fresh.teardown(env, dbc);
}

#[test]
fn bulk_operations_post_bulk_fetch_orientations() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    // A wire-reaching bulk call leaves the rowset position unchanged.
    cursor.ind.fill(SQL_COLUMN_IGNORE);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    cursor.rows.fill(0);
    cursor.ind.fill(0);
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Carol", "Dan"]);
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_PRIOR, 0), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_RELATIVE, 2),
        SQL_SUCCESS
    );
    assert_eq!(cursor.rows(), ["Carol", "Dan"]);
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    assert_eq!(fetch_scroll(cursor.stmt, SQL_FETCH_LAST, 0), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Eve", "Frank"]);
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_ABSOLUTE, 3),
        SQL_SUCCESS
    );
    assert_eq!(cursor.rows(), ["Carol", "Dan"]);
    let mut bookmark: u64 = 2;
    assert_eq!(
        set_pointer(
            cursor.stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            std::ptr::addr_of_mut!(bookmark).cast()
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        fetch_scroll(cursor.stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS
    );
    assert_eq!(cursor.rows(), ["Bob", "Carol"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_after_extended_fetch_is_hy010() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    cursor.execute();
    assert_eq!(
        extended_fetch(cursor.stmt, SQL_FETCH_FIRST as SQLUSMALLINT, 0),
        SQL_SUCCESS
    );
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
    expect_state(cursor.stmt, "HY010", "bulk after extended fetch");
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_add_does_not_join_buffered_page() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    let (_, before_row) = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER);
    cursor.rows.fill(0);
    cursor.rows[..3].copy_from_slice(b"Al\0");
    cursor.rows[NAME_WIDTH..NAME_WIDTH + 3].copy_from_slice(b"Bo\0");
    cursor.ind.fill(2);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_SUCCESS);
    assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1, before_row);

    // The buffered page's rows and fetch order are unchanged: six rows, no
    // inserted rows.
    cursor.ind.fill(0);
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Alice", "Bob"]);
    let mut names = cursor.rows();
    while fetch_scroll(cursor.stmt, SQL_FETCH_NEXT, 0) == SQL_SUCCESS {
        names.extend(cursor.rows());
        if names.len() >= 6 {
            break;
        }
    }
    assert_eq!(names, ["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"]);
    cursor.teardown(env, dbc);
}

const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";

fn bulk_requests(sidecar: &SidecarConfig) -> usize {
    sidecar
        .reported()
        .lines()
        .filter(|line| *line == "request bulk")
        .count()
}

fn raw_param_data(stmt: SQLHSTMT, value: *mut SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and the output cell is either null
    // (an intentional HY009) or writable.
    unsafe { SQLParamData(stmt, value) }
}

fn slot_text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TwoColumnSlot {
    bookmark: u64,
    bookmark_ind: SQLLEN,
    id: [u8; 8],
    id_ind: SQLLEN,
    name: [u8; 16],
    name_ind: SQLLEN,
    _padding: [u8; 8],
}

#[test]
fn bulk_operations_data_at_execution_need_data() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // SQL_ADD with SQL_DATA_AT_EXEC: NEED_DATA, no request, no state change.
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    let before_row = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1;
    let status_before = cursor.status.clone();
    let fetched_before = cursor.fetched;
    let rows_before = cursor.rows.clone();
    cursor.ind.fill(SQL_DATA_AT_EXEC);
    let before_reports = bulk_requests(&sidecar);
    assert_eq!(
        bulk(cursor.stmt, SQL_ADD),
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports);
    assert_eq!(cursor.status, status_before);
    assert_eq!(cursor.fetched, fetched_before);
    assert_eq!(cursor.rows, rows_before);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor.stmt, Some(b"Zoe"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports + 1);
    assert_eq!(cursor.status, [SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 1);
    assert_eq!(cursor.rows, rows_before);
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    assert_eq!(
        set_pos(
            cursor.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(cursor.stmt, "HY109", "flag set after ADD DAE");
    cursor.set_bookmarks(&[7]);
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.rows(), ["Zoe"]);
    expect_success(free_handle(SQL_HANDLE_STMT, cursor.stmt), "free STMT");

    // SQL_LEN_DATA_AT_EXEC(length) (-104 for length 4).
    let mut cursor2 = Cursor::new(dbc, 1);
    writable(cursor2.stmt);
    cursor2.execute();
    cursor2.fetch_first();
    cursor2.rows.fill(0);
    cursor2.rows[..4].copy_from_slice(b"Mia\0");
    cursor2.ind.fill(-104);
    assert_eq!(bulk(cursor2.stmt, SQL_ADD), SQL_NEED_DATA);
    let (return_code, token) = param_data(cursor2.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor2.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor2.stmt, Some(b"Mia"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor2.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor2.stmt)
    );
    assert_eq!(cursor2.status, [SQL_ROW_ADDED]);
    assert_eq!(cursor2.fetched, 1);
    assert_eq!(cursor2.bookmarks, [7]);

    // SQL_UPDATE_BY_BOOKMARK follows the same flow and sets the flag.
    cursor2.set_bookmarks(&[1]);
    cursor2.rows.fill(0);
    cursor2.rows[..7].copy_from_slice(b"Alicia\0");
    cursor2.ind.fill(SQL_DATA_AT_EXEC);
    let before_update = bulk_requests(&sidecar);
    assert_eq!(bulk(cursor2.stmt, SQL_UPDATE_BY_BOOKMARK), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before_update);
    let (return_code, token) = param_data(cursor2.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor2.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor2.stmt, Some(b"Alicia"), 6), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor2.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor2.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_update + 1);
    assert_eq!(cursor2.status, [SQL_ROW_UPDATED]);
    assert_eq!(cursor2.fetched, 1);
    assert_eq!(
        set_pos(
            cursor2.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(
        cursor2.stmt,
        "HY109",
        "flag set after UPDATE_BY_BOOKMARK DAE",
    );
    cursor2.fetch_first();
    assert_eq!(cursor2.rows(), ["Alicia"]);

    // An operation with no data-at-execution cell never returns NEED_DATA.
    cursor2.rows.fill(0);
    cursor2.rows[..4].copy_from_slice(b"Non\0");
    cursor2.ind.fill(3);
    let before_direct = bulk_requests(&sidecar);
    assert_eq!(
        bulk(cursor2.stmt, SQL_ADD),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor2.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_direct + 1);
    assert_eq!(cursor2.status, [SQL_ROW_ADDED]);

    expect_success(free_handle(SQL_HANDLE_STMT, cursor2.stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_data_at_execution_multiple_columns_and_binding_offset() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // Row-wise binding with a 64-byte stride and a 64-byte binding offset:
    // rowset element 1 is slot 1, element 2 is slot 2.
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 2);
    let mut slots = [TwoColumnSlot {
        bookmark: 0,
        bookmark_ind: 0,
        id: [0; 8],
        id_ind: 0,
        name: [0; 16],
        name_ind: 0,
        _padding: [0; 8],
    }; 3];
    let stride = std::mem::size_of::<TwoColumnSlot>() as isize;
    assert_eq!(stride, 64);
    let offset: SQLLEN = stride;
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, stride),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_BIND_OFFSET_PTR,
            std::ptr::addr_of!(offset).cast_mut().cast(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            0,
            SQL_C_VARBOOKMARK,
            std::ptr::addr_of_mut!(slots[0].bookmark).cast(),
            8,
            std::ptr::addr_of_mut!(slots[0].bookmark_ind),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::addr_of_mut!(slots[0].id).cast(),
            8,
            std::ptr::addr_of_mut!(slots[0].id_ind),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::addr_of_mut!(slots[0].name).cast(),
            16,
            std::ptr::addr_of_mut!(slots[0].name_ind),
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 2];
    let mut fetched: SQLULEN = 99;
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
    let mut query = TWO_COLUMN_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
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
    assert_eq!(slot_text(&slots[1].id), "1");
    assert_eq!(slot_text(&slots[1].name), "Alice");
    assert_eq!(slot_text(&slots[2].id), "2");
    assert_eq!(slot_text(&slots[2].name), "Bob");

    for slot in slots.iter_mut().skip(1) {
        slot.bookmark_ind = SQL_DATA_AT_EXEC;
        slot.id_ind = SQL_DATA_AT_EXEC;
        slot.name_ind = SQL_DATA_AT_EXEC;
    }
    slots[1].id.fill(0);
    slots[1].id[..4].copy_from_slice(b"101\0");
    slots[1].name.fill(0);
    slots[1].name[..4].copy_from_slice(b"Zoe\0");
    slots[2].id.fill(0);
    slots[2].id[..4].copy_from_slice(b"102\0");
    slots[2].name.fill(0);
    slots[2].name[..4].copy_from_slice(b"Yan\0");
    let before_add = bulk_requests(&sidecar);
    assert_eq!(
        bulk(stmt, SQL_ADD),
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_add);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[1].id) as usize);
    // The application's marker is readable at the returned token address.
    assert_eq!(
        // SAFETY: the token points into the live slots array.
        unsafe { std::slice::from_raw_parts(token as *const u8, 4) },
        b"101\0"
    );
    assert_eq!(put_data(stmt, Some(b"101"), 3), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[1].name) as usize);
    assert_eq!(put_data(stmt, Some(b"Zoe"), 3), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[2].id) as usize);
    assert_eq!(put_data(stmt, Some(b"102"), 3), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[2].name) as usize);
    assert_eq!(put_data(stmt, Some(b"Yan"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_add + 1);
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(fetched, 2);
    assert_eq!(slots[1].bookmark, 7);
    assert_eq!(slots[2].bookmark, 8);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY109", "flag set after row-wise ADD DAE");
    slots[1].bookmark = 7;
    slots[1].bookmark_ind = 8;
    slots[2].bookmark = 8;
    slots[2].bookmark_ind = 8;
    assert_eq!(
        bulk(stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(slot_text(&slots[1].id), "101");
    assert_eq!(slot_text(&slots[1].name), "Zoe");
    assert_eq!(slot_text(&slots[2].id), "102");
    assert_eq!(slot_text(&slots[2].name), "Yan");

    // SQL_COLUMN_IGNORE and column 0 are never data-at-execution cells.
    slots[1].bookmark_ind = SQL_DATA_AT_EXEC;
    slots[2].bookmark_ind = SQL_DATA_AT_EXEC;
    slots[1].id_ind = SQL_COLUMN_IGNORE;
    slots[2].id_ind = SQL_COLUMN_IGNORE;
    slots[1].name.fill(0);
    slots[1].name[..5].copy_from_slice(b"Zoe2\0");
    slots[2].name.fill(0);
    slots[2].name[..5].copy_from_slice(b"Yan2\0");
    slots[1].name_ind = SQL_DATA_AT_EXEC;
    slots[2].name_ind = SQL_DATA_AT_EXEC;
    let before_ignored = bulk_requests(&sidecar);
    assert_eq!(bulk(stmt, SQL_UPDATE_BY_BOOKMARK), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before_ignored);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[1].name) as usize);
    assert_eq!(put_data(stmt, Some(b"Zoe2"), 4), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(slots[2].name) as usize);
    assert_eq!(put_data(stmt, Some(b"Yan2"), 4), SQL_SUCCESS);
    let (return_code, _) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_ignored + 1);
    assert_eq!(status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(fetched, 2);
    slots[1].bookmark_ind = 8;
    slots[2].bookmark_ind = 8;
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(slot_text(&slots[1].id), "101");
    assert_eq!(slot_text(&slots[1].name), "Zoe2");
    assert_eq!(slot_text(&slots[2].id), "102");
    assert_eq!(slot_text(&slots[2].name), "Yan2");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // Column-wise binding: SQL_C_SLONG stride 4, SQL_C_CHAR BufferLength 16,
    // and the variable bookmark BufferLength 8.
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 2);
    let mut bookmarks = [0u64; 2];
    let mut bookmark_ind = [0 as SQLLEN; 2];
    let mut ids = [0i32; 2];
    let mut id_ind = [0 as SQLLEN; 2];
    let mut names = [0u8; 32];
    let mut name_ind = [0 as SQLLEN; 2];
    assert_eq!(
        bind_column(
            stmt,
            0,
            SQL_C_VARBOOKMARK,
            bookmarks.as_mut_ptr().cast(),
            8,
            bookmark_ind.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_SLONG,
            ids.as_mut_ptr().cast(),
            0,
            id_ind.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind_column(
            stmt,
            2,
            SQL_C_CHAR,
            names.as_mut_ptr().cast(),
            16,
            name_ind.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 2];
    let mut fetched: SQLULEN = 99;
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
    let mut query = TWO_COLUMN_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
    assert_eq!(ids, [1, 2]);
    assert_eq!(slot_text(&names[..16]), "Alice");
    assert_eq!(slot_text(&names[16..]), "Bob");
    bookmark_ind.fill(SQL_DATA_AT_EXEC);
    id_ind.fill(SQL_DATA_AT_EXEC);
    name_ind.fill(SQL_DATA_AT_EXEC);
    let before_column_add = bulk_requests(&sidecar);
    assert_eq!(bulk(stmt, SQL_ADD), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before_column_add);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, ids.as_ptr() as usize);
    assert_eq!(put_data(stmt, Some(&201i32.to_le_bytes()), 4), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, names.as_ptr() as usize);
    assert_eq!(put_data(stmt, Some(b"Mia"), 3), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, ids.as_ptr() as usize + 4);
    assert_eq!(put_data(stmt, Some(&202i32.to_le_bytes()), 4), SQL_SUCCESS);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, names.as_ptr() as usize + 16);
    assert_eq!(put_data(stmt, Some(b"Ned"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_column_add + 1);
    assert_eq!(status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(fetched, 2);
    assert_eq!(bookmarks, [7, 8]);
    bookmarks = [7, 8];
    bookmark_ind.fill(8);
    assert_eq!(bulk(stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(ids, [201, 202]);
    assert_eq!(slot_text(&names[..16]), "Mia");
    assert_eq!(slot_text(&names[16..]), "Ned");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // SQL_NULL_DATA is not a data-at-execution cell.
    let mut null_cursor = Cursor::new(dbc, 2);
    writable(null_cursor.stmt);
    null_cursor.execute();
    null_cursor.fetch_first();
    null_cursor.ind.fill(SQL_DATA_AT_EXEC);
    null_cursor.ind[0] = SQL_NULL_DATA;
    null_cursor.bookmark_ind.fill(SQL_DATA_AT_EXEC);
    null_cursor.rows.fill(0);
    null_cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Dae\0");
    let before_null = bulk_requests(&sidecar);
    assert_eq!(bulk(null_cursor.stmt, SQL_ADD), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before_null);
    let (return_code, token) = param_data(null_cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, null_cursor.rows.as_ptr() as usize + NAME_WIDTH);
    assert_eq!(put_data(null_cursor.stmt, Some(b"Dae"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(null_cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, null_cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_null + 1);
    assert_eq!(null_cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(null_cursor.fetched, 2);
    assert_eq!(null_cursor.bookmarks, [7, 8]);
    null_cursor.set_bookmarks(&[7, 8]);
    assert_eq!(bulk(null_cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(null_cursor.ind, [SQL_NULL_DATA, 3]);
    assert_eq!(null_cursor.rows(), ["", "Dae"]);
    expect_success(free_handle(SQL_HANDLE_STMT, null_cursor.stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_data_at_execution_chunking_and_param_data_rules() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();

    // Outside a sequence SQLPutData and SQLParamData are HY010.
    assert_eq!(put_data(cursor.stmt, Some(b"x"), 1), SQL_ERROR);
    expect_state(cursor.stmt, "HY010", "put_data outside sequence");
    assert_eq!(param_data(cursor.stmt).0, SQL_ERROR);
    expect_state(cursor.stmt, "HY010", "param_data outside sequence");

    // SQL_LEN_DATA_AT_EXEC(2) (-102) with a 5-byte value: NEED_LONG_DATA_LEN
    // is "N", so the macro length is ignored and the value is chunked.
    cursor.ind.fill(-102);
    let before_chunks = bulk_requests(&sidecar);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
    assert_eq!(bulk_requests(&sidecar), before_chunks);
    // PutData before the token is reported is HY010.
    assert_eq!(put_data(cursor.stmt, Some(b"x"), 1), SQL_ERROR);
    expect_state(cursor.stmt, "HY010", "put_data before token");
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    // A second SQLParamData without SQLPutData is HY010.
    assert_eq!(param_data(cursor.stmt).0, SQL_ERROR);
    expect_state(cursor.stmt, "HY010", "double param_data");
    // A null ValuePtrPtr while active is HY009.
    assert_eq!(raw_param_data(cursor.stmt, std::ptr::null_mut()), SQL_ERROR);
    expect_state(cursor.stmt, "HY009", "null ValuePtrPtr");
    assert_eq!(put_data(cursor.stmt, None, SQL_DEFAULT_PARAM), SQL_ERROR);
    expect_state(cursor.stmt, "07S01", "default parameter");
    assert_eq!(put_data(cursor.stmt, None, 1), SQL_ERROR);
    expect_state(cursor.stmt, "HY009", "null DataPtr non-zero length");
    assert_eq!(put_data(cursor.stmt, Some(b"x"), -7), SQL_ERROR);
    expect_state(cursor.stmt, "HY090", "negative length");
    assert_eq!(put_data(cursor.stmt, Some(b"He"), 2), SQL_SUCCESS);
    assert_eq!(
        put_data(cursor.stmt, Some(b"llo\0"), SQL_NTS as SQLLEN),
        SQL_SUCCESS
    );
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_chunks + 1);
    assert_eq!(cursor.status, [SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 1);
    assert_eq!(cursor.bookmarks, [7]);
    cursor.set_bookmarks(&[7]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Hello"]);

    // SQL_NULL_DATA supplies a NULL cell; data after NULL is HY020.
    cursor.ind.fill(SQL_DATA_AT_EXEC);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor.stmt, None, SQL_NULL_DATA), SQL_SUCCESS);
    assert_eq!(put_data(cursor.stmt, Some(b"x"), 1), SQL_ERROR);
    expect_state(cursor.stmt, "HY020", "data after null");
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(cursor.bookmarks, [8]);
    cursor.set_bookmarks(&[8]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.ind, [SQL_NULL_DATA]);
    assert_eq!(
        cursor.rows(),
        ["Hello"],
        "NULL leaves the data buffer untouched"
    );

    // NULL after data is HY020; the supplied value still completes.
    cursor.rows.fill(0);
    cursor.rows[..4].copy_from_slice(b"Zed\0");
    cursor.ind.fill(SQL_DATA_AT_EXEC);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor.stmt, Some(b"Zed"), 3), SQL_SUCCESS);
    assert_eq!(put_data(cursor.stmt, None, SQL_NULL_DATA), SQL_ERROR);
    expect_state(cursor.stmt, "HY020", "null after data");
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(cursor.bookmarks, [9]);
    cursor.set_bookmarks(&[9]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert_eq!(cursor.rows(), ["Zed"]);
    expect_success(free_handle(SQL_HANDLE_STMT, cursor.stmt), "free STMT");

    // A fixed-width C type second SQLPutData call is HY019.
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    rowset(stmt, 1);
    let mut id: i32 = 0;
    let mut id_ind: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::addr_of_mut!(id).cast(),
            0,
            std::ptr::addr_of_mut!(id_ind),
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    let mut query = ID_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    id_ind = SQL_DATA_AT_EXEC;
    assert_eq!(bulk(stmt, SQL_ADD), SQL_NEED_DATA);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, std::ptr::addr_of!(id) as usize);
    assert_eq!(put_data(stmt, Some(&5i32.to_le_bytes()), 4), SQL_SUCCESS);
    assert_eq!(put_data(stmt, Some(&6i32.to_le_bytes()), 4), SQL_ERROR);
    expect_state(stmt, "HY019", "fixed width second chunk");
    let (return_code, _) = param_data(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(status, [SQL_ROW_ADDED]);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // SQL_NEED_LONG_DATA_LEN reports "N".
    let (return_code, bytes, length) = get_info(dbc, 111, 16, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(length, 1);
    assert_eq!(bytes[0], b'N');

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bulk_operations_data_at_execution_cancel_and_final_failure() {
    // Cancel during the column sequence, then a host conversion error at
    // completion.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        let before_row = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1;
        let status_before = cursor.status.clone();
        let fetched_before = cursor.fetched;
        let rows_before = cursor.rows.clone();
        cursor.ind.fill(SQL_DATA_AT_EXEC);
        let before_reports = bulk_requests(&sidecar);
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
        assert_eq!(bulk_requests(&sidecar), before_reports);
        assert_eq!(cancel(cursor.stmt), SQL_SUCCESS);
        assert_eq!(
            bulk_requests(&sidecar),
            before_reports,
            "cancel sends no bulk request"
        );
        assert_eq!(cursor.status, status_before);
        assert_eq!(cursor.fetched, fetched_before);
        assert_eq!(cursor.rows, rows_before);
        assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
        assert_eq!(param_data(cursor.stmt).0, SQL_ERROR);
        expect_state(cursor.stmt, "HY010", "cancel cleared the sequence");
        // The flag was not set, so SQLSetPos works.
        assert_eq!(
            set_pos(
                cursor.stmt,
                1,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_SUCCESS
        );
        // A later SQLBulkOperations succeeds.
        cursor.rows.fill(0);
        cursor.rows[..4].copy_from_slice(b"Cat\0");
        cursor.rows[NAME_WIDTH..NAME_WIDTH + 4].copy_from_slice(b"Dog\0");
        cursor.ind.fill(3);
        assert_eq!(
            bulk(cursor.stmt, SQL_ADD),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_STMT, cursor.stmt)
        );
        assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
        assert_eq!(cursor.fetched, 2);
        assert_eq!(cursor.bookmarks, [7, 8]);
        expect_success(free_handle(SQL_HANDLE_STMT, cursor.stmt), "free STMT");

        // A host conversion error at completion sends no request, sets the
        // row status ERROR, and clears the sequence.
        let stmt = statement(dbc);
        static_cursor(stmt);
        writable(stmt);
        rowset(stmt, 1);
        let mut buffer = [0u8; 8];
        let mut indicator: SQLLEN = 0;
        assert_eq!(
            bind_column(
                stmt,
                1,
                SQL_C_CHAR,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLLEN,
                std::ptr::addr_of_mut!(indicator),
            ),
            SQL_SUCCESS
        );
        let mut status = [SQL_ROW_NOROW; 1];
        assert_eq!(
            set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr().cast()),
            SQL_SUCCESS
        );
        let mut query = ID_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(query.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        indicator = SQL_DATA_AT_EXEC;
        assert_eq!(bulk(stmt, SQL_ADD), SQL_NEED_DATA);
        let before_conversion = bulk_requests(&sidecar);
        let (return_code, token) = param_data(stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(token, buffer.as_ptr() as usize);
        assert_eq!(put_data(stmt, Some(b"abc"), 3), SQL_SUCCESS);
        let (return_code, _) = param_data(stmt);
        assert_eq!(return_code, SQL_ERROR);
        expect_state(stmt, "22018", "assembled conversion error");
        assert_eq!(
            bulk_requests(&sidecar),
            before_conversion,
            "conversion error sends no bulk request"
        );
        assert_eq!(status, [SQL_ROW_ERROR]);
        assert_eq!(diag_row_number(stmt, 1), 1);
        assert_eq!(param_data(stmt).0, SQL_ERROR);
        expect_state(stmt, "HY010", "sequence cleared after conversion error");
        expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
        expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
        expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
    }

    // Mixed per-row failure: SWI, [ADDED, ERROR], row number 2.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "2");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 2);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        cursor.ind.fill(SQL_DATA_AT_EXEC);
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
        let (return_code, token) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(token, cursor.rows.as_ptr() as usize);
        assert_eq!(put_data(cursor.stmt, Some(b"Aaa"), 3), SQL_SUCCESS);
        let (return_code, token) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(token, cursor.rows.as_ptr() as usize + NAME_WIDTH);
        assert_eq!(put_data(cursor.stmt, Some(b"Bbb"), 3), SQL_SUCCESS);
        let (return_code, _) = param_data(cursor.stmt);
        assert_eq!(
            return_code,
            SQL_SUCCESS_WITH_INFO,
            "{}",
            diagnostics(SQL_HANDLE_STMT, cursor.stmt)
        );
        assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ERROR]);
        assert_eq!(cursor.fetched, 2);
        expect_state(cursor.stmt, "HY000", "mixed per-row failure");
        assert_eq!(diag_row_number(cursor.stmt, 1), 2);
        assert_eq!(param_data(cursor.stmt).0, SQL_ERROR);
        expect_state(cursor.stmt, "HY010", "sequence cleared after mixed failure");
        assert_eq!(
            set_pos(
                cursor.stmt,
                1,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_state(cursor.stmt, "HY109", "flag set after wire-reaching ADD");
        cursor.teardown(env, dbc);
    }

    // All rows fail, rowset size 1: SQL_ERROR with the per-row SQLSTATE.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 1);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        cursor.ind.fill(SQL_DATA_AT_EXEC);
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
        let (return_code, token) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(token, cursor.rows.as_ptr() as usize);
        assert_eq!(put_data(cursor.stmt, Some(b"Bad"), 3), SQL_SUCCESS);
        let (return_code, _) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_ERROR);
        expect_state(cursor.stmt, "HY000", "all-fail per-row");
        assert_eq!(cursor.status, [SQL_ROW_ERROR]);
        assert_eq!(cursor.fetched, 1);
        assert_eq!(diag_row_number(cursor.stmt, 1), 1);
        cursor.teardown(env, dbc);
    }

    // Whole-call failure: SQL_ERROR with the sidecar SQLSTATE, unchanged
    // statuses/rows-fetched/buffers, and the flag set.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_WHOLE_FAIL", "1");
        sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 1);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        let status_before = cursor.status.clone();
        let fetched_before = cursor.fetched;
        let rows_before = cursor.rows.clone();
        cursor.ind.fill(SQL_DATA_AT_EXEC);
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_NEED_DATA);
        let (return_code, _) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(put_data(cursor.stmt, Some(b"Bad"), 3), SQL_SUCCESS);
        let (return_code, _) = param_data(cursor.stmt);
        assert_eq!(return_code, SQL_ERROR);
        expect_state(cursor.stmt, "42000", "whole-call failure");
        assert_eq!(cursor.status, status_before);
        assert_eq!(cursor.fetched, fetched_before);
        assert_eq!(cursor.rows, rows_before);
        assert_eq!(
            set_pos(
                cursor.stmt,
                1,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_state(cursor.stmt, "HY109", "flag set after whole failure");
        cursor.teardown(env, dbc);
    }
}

#[test]
fn set_pos_multirow_update_data_at_execution_need_data() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // Row operation array [PROCEED, IGNORE]: only row 1 is targeted.
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    let before_row = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1;
    let status_before = cursor.status.clone();
    let fetched_before = cursor.fetched;
    let rows_before = cursor.rows.clone();
    let mut operations = [SQL_ROW_PROCEED, SQL_ROW_IGNORE];
    assert_eq!(
        set_pointer(
            cursor.stmt,
            SQL_ATTR_ROW_OPERATION_PTR,
            operations.as_mut_ptr().cast(),
        ),
        SQL_SUCCESS
    );
    cursor.ind.fill(SQL_DATA_AT_EXEC);
    let before_reports = bulk_requests(&sidecar);
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports);
    assert_eq!(cursor.status, status_before);
    assert_eq!(cursor.fetched, fetched_before);
    assert_eq!(cursor.rows, rows_before);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor.stmt, Some(b"Row1New"), 7), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports + 1);
    assert_eq!(cursor.status, [SQL_ROW_UPDATED, SQL_ROW_SUCCESS]);
    assert_eq!(cursor.fetched, 1);
    assert_eq!(cursor.rows, rows_before);
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    cursor.fetch_first();
    assert_eq!(cursor.rows(), ["Row1New", "Bob"]);
    expect_success(free_handle(SQL_HANDLE_STMT, cursor.stmt), "free STMT");

    // Two targeted rows: tokens in row order, both values assembled.
    let mut two = Cursor::new(dbc, 2);
    writable(two.stmt);
    two.execute();
    two.fetch_first();
    two.ind.fill(SQL_DATA_AT_EXEC);
    let before_two = bulk_requests(&sidecar);
    assert_eq!(
        set_pos(
            two.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_NEED_DATA
    );
    assert_eq!(bulk_requests(&sidecar), before_two);
    let (return_code, token) = param_data(two.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, two.rows.as_ptr() as usize);
    assert_eq!(put_data(two.stmt, Some(b"First"), 5), SQL_SUCCESS);
    let (return_code, token) = param_data(two.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, two.rows.as_ptr() as usize + NAME_WIDTH);
    assert_eq!(put_data(two.stmt, Some(b"Second"), 6), SQL_SUCCESS);
    let (return_code, _) = param_data(two.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, two.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_two + 1);
    assert_eq!(two.status, [SQL_ROW_UPDATED, SQL_ROW_UPDATED]);
    assert_eq!(two.fetched, 2);
    two.fetch_first();
    assert_eq!(two.rows(), ["First", "Second"]);
    expect_success(free_handle(SQL_HANDLE_STMT, two.stmt), "free STMT");

    // NOROW/DELETED/ERROR elements are not targeted; they remain per-row
    // failures in the final result.
    let mut mixed = Cursor::new(dbc, 4);
    writable(mixed.stmt);
    mixed.execute();
    mixed.fetch_first();
    mixed.status.copy_from_slice(&[
        SQL_ROW_SUCCESS,
        SQL_ROW_NOROW,
        SQL_ROW_DELETED,
        SQL_ROW_ERROR,
    ]);
    mixed.ind.fill(SQL_DATA_AT_EXEC);
    assert_eq!(
        set_pos(
            mixed.stmt,
            0,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_NEED_DATA
    );
    let (return_code, token) = param_data(mixed.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, mixed.rows.as_ptr() as usize);
    assert_eq!(put_data(mixed.stmt, Some(b"OnlyRow1"), 8), SQL_SUCCESS);
    let (return_code, _) = param_data(mixed.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, mixed.stmt)
    );
    assert_eq!(
        mixed.status,
        [SQL_ROW_UPDATED, SQL_ROW_ERROR, SQL_ROW_ERROR, SQL_ROW_ERROR]
    );
    assert_eq!(mixed.fetched, 4);
    assert_eq!(diag_row_number(mixed.stmt, 1), 2);
    expect_success(free_handle(SQL_HANDLE_STMT, mixed.stmt), "free STMT");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn set_pos_sql_add_alias_data_at_execution_need_data() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 2);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    let before_row = get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1;
    let status_before = cursor.status.clone();
    let fetched_before = cursor.fetched;
    let rows_before = cursor.rows.clone();
    cursor.ind.fill(SQL_DATA_AT_EXEC);
    cursor.bookmark_ind.fill(SQL_DATA_AT_EXEC);
    let before_reports = bulk_requests(&sidecar);
    assert_eq!(
        set_pos(
            cursor.stmt,
            0,
            SQL_ADD as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports);
    assert_eq!(cursor.status, status_before);
    assert_eq!(cursor.fetched, fetched_before);
    assert_eq!(cursor.rows, rows_before);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize);
    assert_eq!(put_data(cursor.stmt, Some(b"NewOne"), 6), SQL_SUCCESS);
    let (return_code, token) = param_data(cursor.stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, cursor.rows.as_ptr() as usize + NAME_WIDTH);
    assert_eq!(put_data(cursor.stmt, Some(b"NewTwo"), 6), SQL_SUCCESS);
    let (return_code, _) = param_data(cursor.stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(bulk_requests(&sidecar), before_reports + 1);
    assert_eq!(cursor.status, [SQL_ROW_ADDED, SQL_ROW_ADDED]);
    assert_eq!(cursor.fetched, 2);
    assert_eq!(cursor.bookmarks, [7, 8]);
    assert_eq!(cursor.bookmark_ind, [8, 8]);
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER).1, before_row);
    assert_eq!(
        set_pos(
            cursor.stmt,
            1,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT
        ),
        SQL_ERROR
    );
    expect_state(cursor.stmt, "HY109", "flag set after SQL_ADD alias DAE");
    cursor.set_bookmarks(&[7, 8]);
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.rows(), ["NewOne", "NewTwo"]);
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_bulk_read_only_capability() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    sidecar.set_env("MOCK_SIDECAR_BULK_NO_SET_POS", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    cursor.execute();
    cursor.fetch_first();

    // Effective bulk read allows FETCH_BY_BOOKMARK even at READ_ONLY.
    cursor.set_bookmarks(&[1]);
    assert_eq!(
        bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "fetch by bookmark: {}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(cursor.rows(), ["Alice"]);
    assert_eq!(cursor.status, [SQL_ROW_SUCCESS]);

    // Writes stop at the effective READ_ONLY concurrency gate with HY092.
    for operation in [SQL_ADD, SQL_UPDATE_BY_BOOKMARK, SQL_DELETE_BY_BOOKMARK] {
        assert_eq!(bulk(cursor.stmt, operation), SQL_ERROR, "op {operation}");
        expect_state(cursor.stmt, "HY092", "effective read-only write");
    }

    // Multirow SQLSetPos keeps the existing supports_set_pos gate: HYC00
    // before any request. A fetch clears the bulk position-undefined flag.
    cursor.fetch_first();
    let before = sidecar.reported();
    for operation in [SQL_REFRESH, SQL_UPDATE, SQL_DELETE] {
        assert_eq!(
            set_pos(
                cursor.stmt,
                0,
                operation as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR,
            "multirow op {operation}"
        );
        expect_state(cursor.stmt, "HYC00", "multirow without set_pos support");
    }
    assert_eq!(
        sidecar.reported(),
        before,
        "no bulk request for a multirow SQLSetPos without set_pos"
    );
    cursor.teardown(env, dbc);
}

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let text = std::fs::read_to_string(root.join(relative));
    assert!(text.is_ok(), "read {relative}: {:?}", text.as_ref().err());
    text.unwrap_or_default()
}

#[test]
fn bulk_operations_request_budget_and_reply_bounds() {
    // Rowset cap stays at 65,535.
    {
        let _sidecar = mock();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let stmt = statement(dbc);
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 65535),
            SQL_SUCCESS
        );
        assert_eq!(
            get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE),
            (SQL_SUCCESS, 65535)
        );
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 65536),
            SQL_ERROR
        );
        expect_state(stmt, "HY024", "rowset above the cap");
        assert_eq!(
            get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE),
            (SQL_SUCCESS, 65535)
        );
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    // The incremental request budget is a host unit test
    // (`bulk_budget_allows` / `bulk_row_wire_len` in `bulk.rs`).

    // A sidecar reply over the message bound is a whole-request HY000 with
    // empty bulk_rows; the session survives.
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_REPLY_LIMIT", "1");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 1);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        cursor.set_bookmarks(&[1]);
        let before = sidecar
            .reported()
            .lines()
            .filter(|line| *line == "request bulk")
            .count();
        assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_ERROR);
        expect_state(cursor.stmt, "HY000", "oversize bulk reply");
        assert_eq!(
            sidecar
                .reported()
                .lines()
                .filter(|line| *line == "request bulk")
                .count(),
            before + 1
        );
        // The request reached the wire, so the block position is undefined;
        // a fetch clears it and proves the session still works.
        assert_eq!(
            set_pos(
                cursor.stmt,
                1,
                SQL_POSITION as SQLUSMALLINT,
                SQL_LOCK_NO_CHANGE as SQLUSMALLINT
            ),
            SQL_ERROR
        );
        expect_state(cursor.stmt, "HY109", "position undefined after reply error");
        cursor.fetch_first();
        cursor.teardown(env, dbc);
    }

    // Per-row diagnostics retain at most MAX_RECORDS (16).
    {
        let sidecar = mock();
        sidecar.set_mode("bulk");
        sidecar.set_env("MOCK_SIDECAR_BULK_FAIL_ROW", "all");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 20);
        writable(cursor.stmt);
        cursor.execute();
        cursor.fetch_first();
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_ERROR);
        expect_state(cursor.stmt, "HY000", "all rows failed");
        assert_eq!(get_diag_field(SQL_HANDLE_STMT, cursor.stmt).1, 16);
        assert_eq!(cursor.status, [SQL_ROW_ERROR; 20]);
        assert_eq!(cursor.fetched, 20);
        cursor.teardown(env, dbc);
    }
}

#[test]
fn bulk_operations_wire_shape_and_governed_classification() {
    let driver = repo_file("proto/driver.proto");
    assert!(driver.contains("BulkRequest bulk = 46;"));
    assert!(driver.contains("bool supports_bulk_operations = 18;"));
    assert!(driver.contains("bool supports_bulk_operations = 25;"));
    assert!(driver.contains("repeated BulkRowResult bulk_rows = 14;"));

    let statement = repo_file("proto/statement.proto");
    for needle in [
        "message BulkRow {",
        "uint64 bookmark = 1;",
        "uint64 row_number = 2;",
        "repeated SetPosValue values = 3;",
        "message BulkRequest {",
        "uint64 connection_id = 1;",
        "uint64 statement_id = 2;",
        "BulkOperation operation = 3;",
        "repeated BulkRow rows = 4;",
        "message BulkRowResult {",
        "bool success = 1;",
        "string sql_state = 2;",
        "string error_message = 3;",
        "repeated Diagnostic diagnostics = 4;",
        "Row row = 5;",
        "uint64 bookmark = 6;",
        "BULK_OPERATION_ADD = 1;",
        "BULK_OPERATION_UPDATE_BY_BOOKMARK = 2;",
        "BULK_OPERATION_DELETE_BY_BOOKMARK = 3;",
        "BULK_OPERATION_FETCH_BY_BOOKMARK = 4;",
        "BULK_OPERATION_REFRESH_ROWS = 5;",
        "BULK_OPERATION_UPDATE_ROWS = 6;",
        "BULK_OPERATION_DELETE_ROWS = 7;",
    ] {
        assert!(statement.contains(needle), "missing {needle}");
    }

    // The governed list is 37 operations (26 governed / 11 exempt), and the
    // server authorization policy extracts the bulk connection/statement ids.
    assert_eq!(Operation::Bulk.as_str(), "bulk");
    assert!(Operation::Bulk.governed());
    let authorization = repo_file("crates/flex-odbc-server/src/authorization.rs");
    assert!(authorization.contains("request::Body::Bulk("));
    let mock_mode = repo_file("test-harness/src/bin/mock_sidecar/mode.rs");
    assert!(mock_mode.contains("request::Body::Bulk(_) => Operation::Bulk"));
    assert!(mock_mode.contains("Self::Bulk => \"bulk\""));
    assert!(repo_file("sdk/src/ipc/mod.rs").contains("pub const PROTOCOL_VERSION: u32 = 1;"));

    // Generated field tags: hello request 18, hello response 25, request 46,
    // reply 14.
    let hello_request = HelloRequest {
        supports_bulk_operations: true,
        ..Default::default()
    };
    assert_eq!(hello_request.encode_to_vec(), [0x90, 0x01, 0x01]);
    let hello_response = HelloResponse {
        supports_bulk_operations: true,
        ..Default::default()
    };
    assert_eq!(hello_response.encode_to_vec(), [0xc8, 0x01, 0x01]);
    let request = Request {
        protocol_version: 1,
        request_id: 7,
        body: Some(request::Body::Bulk(BulkRequest {
            connection_id: 1,
            statement_id: 2,
            operation: BulkOperation::Add as i32,
            rows: vec![BulkRow {
                bookmark: 3,
                row_number: 4,
                values: Vec::new(),
            }],
        })),
    };
    let encoded = request.encode_to_vec();
    assert!(
        encoded.windows(2).any(|pair| pair == [0xf2, 0x02]),
        "field 46 length-delimited tag: {encoded:?}"
    );
}

#[test]
fn bulk_operations_host_wire_gating() {
    // Default and set-pos modes do not advertise the bulk bit: no bulk
    // request reaches the wire.
    for mode in ["ok", "set-pos"] {
        let sidecar = mock();
        sidecar.set_mode(mode);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let mut cursor = Cursor::new(dbc, 1);
        if mode == "set-pos" {
            writable(cursor.stmt);
        }
        cursor.execute();
        cursor.fetch_first();
        assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_ERROR, "mode {mode}");
        expect_state(cursor.stmt, "HYC00", "bulk without the capability");
        assert!(
            !sidecar
                .reported()
                .lines()
                .any(|line| line == "request bulk"),
            "no bulk request in mode {mode}: {}",
            sidecar.reported()
        );
        cursor.teardown(env, dbc);
    }

    // Bulk mode advertises static + bookmarks + set_pos + bulk and receives
    // the bulk request.
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    cursor.set_bookmarks(&[1]);
    assert_eq!(bulk(cursor.stmt, SQL_FETCH_BY_BOOKMARK), SQL_SUCCESS);
    assert!(
        sidecar
            .reported()
            .lines()
            .any(|line| line == "request bulk"),
        "bulk mode receives the request: {}",
        sidecar.reported()
    );
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_mock_bulk_mode_contract() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    sidecar.set_env("MOCK_SIDECAR_BULK_WHOLE_FAIL", "1");
    sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    sidecar.set_env("MOCK_SIDECAR_MESSAGE", "mock bulk whole failure");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let mut cursor = Cursor::new(dbc, 1);
    writable(cursor.stmt);
    cursor.execute();
    cursor.fetch_first();
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));
    cursor.rows.fill(0);
    cursor.rows[..4].copy_from_slice(b"Zed\0");
    cursor.ind.fill(3);
    assert_eq!(bulk(cursor.stmt, SQL_ADD), SQL_ERROR);
    expect_state(cursor.stmt, "42000", "mock whole failure");
    assert!(
        diagnostics(SQL_HANDLE_STMT, cursor.stmt).contains("mock bulk whole failure"),
        "{}",
        diagnostics(SQL_HANDLE_STMT, cursor.stmt)
    );
    assert_eq!(get_ulen(cursor.stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));
    assert!(
        sidecar
            .reported()
            .lines()
            .any(|line| line == "request bulk")
    );
    cursor.teardown(env, dbc);
}

#[test]
fn bulk_operations_csharp_java_dispatcher_updates() {
    let cs = repo_file("samples/csharp-sample/src/Server/GrpcService.cs");
    assert!(cs.contains("case Request.BodyOneofCase.Bulk:"));
    assert!(cs.contains("return \"bulk\";"));
    assert!(!cs.to_lowercase().contains("supportsbulkoperations"));
    let java =
        repo_file("samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java");
    assert!(java.contains("case BULK -> \"bulk\";"));
    assert!(java.contains("id(request.getBulk().getConnectionId())"));
    assert!(!java.to_lowercase().contains("supportsbulkoperations"));
    let operation_enum = repo_file("test-harness/tests/server_operation_enum.rs");
    assert!(operation_enum.contains("const GOVERNED: [&str; 27]"));
    assert!(operation_enum.contains("\"bulk\""));
}

/// A `SQLBulkOperations` bound `SQL_C_NUMERIC` input uses the ARD
/// `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`, not the struct's own bytes.
#[test]
fn bulk_operations_bound_numeric_uses_ard_precision_scale() {
    let sidecar = mock();
    sidecar.set_mode("bulk");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    static_cursor(stmt);
    writable(stmt);
    variable_bookmarks(stmt);
    rowset(stmt, 1);

    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "ARD handle");
    assert_eq!(
        set_desc_field_numeric(ard, 1, SQL_DESC_PRECISION as SQLSMALLINT, 5, 0),
        SQL_SUCCESS,
        "ARD precision"
    );
    assert_eq!(
        set_desc_field_numeric(ard, 1, SQL_DESC_SCALE as SQLSMALLINT, 2, 0),
        SQL_SUCCESS,
        "ARD scale"
    );

    let mut bookmarks = [0u64];
    let mut bookmark_ind = [0 as SQLLEN];
    assert_eq!(
        bind_bookmark(stmt, bookmarks.as_mut_ptr(), bookmark_ind.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut numeric = [0u8; 19];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_column(
            stmt,
            1,
            SQL_C_NUMERIC,
            numeric.as_mut_ptr().cast(),
            19,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW];
    let mut fetched: SQLULEN = 0;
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

    let mut query = b"select revenue from orders order by order_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let fetched_row = fetch_scroll(stmt, SQL_FETCH_FIRST, 0);
    assert!(
        matches!(fetched_row, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO),
        "fetch first: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Magnitude 12345 with deliberate struct precision 9 / scale 7 bytes; the
    // ARD's scale 2 makes the value 123.45.
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    numeric.fill(0);
    numeric[0] = 9;
    numeric[1] = 7;
    numeric[2] = 1;
    numeric[3..5].copy_from_slice(&12_345u16.to_le_bytes());
    indicator = 19;
    assert_eq!(
        bulk(stmt, SQL_UPDATE_BY_BOOKMARK),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);
    assert_eq!(fetched, 1);

    // Unbind so the fetch does not rewrite the numeric struct, then read the
    // updated cell back as a double.
    expect_success(free_stmt(stmt, SQL_UNBIND), "unbind");
    bookmarks[0] = 1;
    bookmark_ind[0] = 8;
    assert_eq!(
        bulk(stmt, SQL_FETCH_BY_BOOKMARK),
        SQL_SUCCESS,
        "fetch by bookmark: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut value: f64 = 0.0;
    let mut indicator: SQLLEN = 0;
    // SAFETY: the double and indicator are sized for SQL_C_DOUBLE.
    let fetched_value = unsafe {
        SQLGetData(
            stmt,
            1,
            SQL_C_DOUBLE,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<f64>() as SQLLEN,
            &mut indicator,
        )
    };
    assert_eq!(
        fetched_value,
        SQL_SUCCESS,
        "getdata: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!((value - 123.45).abs() < 1e-9, "updated value {value}");
    assert_eq!(indicator, 8);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
