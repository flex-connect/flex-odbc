//! SDK conformance: host-only `SQLFetch` behavior.
//!
//! The golden replay covers fetching a result set to its end, fetching before
//! execute, and empty result sets (`fetch_until_end`,
//! `fetch_before_exec_direct`, `fetch_empty_result_set`). This file keeps the
//! two cases a SQL Server capture cannot express: the `FetchRequest` path
//! (`fetch-batches` mode) and statement invalidation after a disconnect.

#![allow(clippy::too_many_lines)]

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_SLONG};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NORMAL_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NO_RESULT_QUERY: &[u8] =
    b"create table row_count_temp (id int not null, name varchar(20) null)\0";
const INTERVAL_SQL_YEAR_QUERY: &[u8] = b"select 'INTERVAL ''123'' YEAR(3)' as iv_col\0";
const INTERVAL_SQL_SECOND_QUERY: &[u8] = b"select 'INTERVAL ''59.163'' SECOND(3)' as iv_sec\0";

/// A bound data buffer left at this sentinel means the driver wrote nothing.
const SLONG_SENTINEL: i32 = 0x7F7F_7F7F;
/// A bound indicator cell left at this sentinel means the driver wrote nothing.
const INDICATOR_SENTINEL: SQLLEN = -99_999;

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn get_uinteger(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is the width
    // the statement attributes read here use.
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
fn statement_fetch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- SQLDisconnect invalidates the live statement handle --------------
    // `disconnect_with_live_statement` is not replayable (it uses SQLPrepare,
    // which the replay runner does not map yet), so this stays host-only.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(fetch(stmt), SQL_INVALID_HANDLE);
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- has_more crosses the FetchRequest path ---------------------------
    // Mock-only: the capture runner sees one page per execute, not the host's
    // second request for continuation rows.
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);

    // The first row is buffered by exec_direct; the remaining rows arrive
    // through a fetch request, and the cursor still ends after six rows.
    for _ in 0..6 {
        assert_eq!(fetch(stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // --- A block rowset spans the FetchRequest page boundary ---------------
    // `fetch-batches` returns one row, then the remaining rows from the next
    // fetch request. A rowset of three therefore spans both pages.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    // SAFETY: the statement is live and integer/pointer attributes pass their
    // value in ValuePtr.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
    }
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
    fetched = 99;
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetched, 0);

    // --- SQLGetData is HY109 while a block rowset is positioned -------------
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "block rowset get_data");
    // SAFETY: the statement is live and the size is passed by value.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
    }
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // --- MAX_ROWS caps the rowset across the page boundary -----------------
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    // SAFETY: the statement is live and the values are passed by value.
    unsafe {
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_MAX_ROWS, 5 as SQLPOINTER, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3 as SQLPOINTER, 0),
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

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    config.clear_mode();
}

/// `SQLFetch` distinguishes a never-executed statement (HY010) from an executed
/// statement without a result set (24000), and a re-execute or a cursor reset
/// replaces the state.
#[test]
fn statement_fetch_cursor_state_without_a_result_set() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Never executed.
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch before execute");

    // Prepared but not executed.
    let mut prepared = NORMAL_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch after prepare");

    // A successful non-query leaves the statement executed with no result set.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "fetch after non-query");

    // A later SELECT execute replaces the non-query state.
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // SQLFreeStmt(SQL_CLOSE) with no cursor open has no effect: the executed
    // non-query state survives, so the next fetch is still 24000.
    execute(stmt, NO_RESULT_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "free_stmt SQL_CLOSE");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "fetch after closing a non-query",
    );

    // SQLCloseCursor with no cursor open stays 24000, even after a non-query.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(close_cursor(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "close cursor on a non-query",
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQL_RD_OFF` before execute positions the cursor without writing the bound
/// buffers; `SQL_ATTR_ROW_NUMBER` still reports the positioned row.
#[test]
fn retrieve_data_off_fetch_single_row() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    let mut data = [SLONG_SENTINEL; 1];
    let mut indicator = [INDICATOR_SENTINEL; 1];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicator.as_mut_ptr()),
        SQL_SUCCESS
    );
    execute(stmt, NORMAL_QUERY);

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(data, [SLONG_SENTINEL], "the bound data buffer was written");
    assert_eq!(
        indicator,
        [INDICATOR_SENTINEL],
        "the bound indicator buffer was written"
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The default `SQL_RD_ON` keeps writing the bound buffers.
#[test]
fn retrieve_data_on_default_fetch() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_RETRIEVE_DATA),
        (SQL_SUCCESS, SQL_RD_ON as SQLUINTEGER)
    );
    let mut data = [SLONG_SENTINEL; 1];
    let mut indicator = [INDICATOR_SENTINEL; 1];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicator.as_mut_ptr()),
        SQL_SUCCESS
    );
    execute(stmt, NORMAL_QUERY);

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(data, [1]);
    assert_eq!(indicator, [4]);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQL_RD_OFF` on an open cursor is honored immediately (no `01S02`), the next
/// fetch skips the bound writes, and `SQL_RD_ON` restores retrieval.
#[test]
fn retrieve_data_off_open_cursor_toggle() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    let mut data = [SLONG_SENTINEL; 1];
    let mut indicator = [INDICATOR_SENTINEL; 1];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicator.as_mut_ptr()),
        SQL_SUCCESS
    );
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((data[0], indicator[0]), (1, 4));

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
        SQL_NO_DATA,
        "a set on an open cursor must not post 01S02"
    );
    data = [SLONG_SENTINEL];
    indicator = [INDICATOR_SENTINEL];
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        (data[0], indicator[0]),
        (SLONG_SENTINEL, INDICATOR_SENTINEL)
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 2));

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_ON),
        SQL_SUCCESS
    );
    data = [SLONG_SENTINEL];
    indicator = [INDICATOR_SENTINEL];
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((data[0], indicator[0]), (3, 4));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The value set before execute reads back through `SQLGetStmtAttr`.
#[test]
fn retrieve_data_off_read_back() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_RETRIEVE_DATA),
        (SQL_SUCCESS, SQL_RD_OFF as SQLUINTEGER)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQLGetData` still reads the row a `SQL_RD_OFF` fetch positioned, even when
/// the column is also bound (the reference is silent; driver-defined).
#[test]
fn retrieve_data_off_get_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    let mut data = [SLONG_SENTINEL; 1];
    let mut indicator = [INDICATOR_SENTINEL; 1];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicator.as_mut_ptr()),
        SQL_SUCCESS
    );
    execute(stmt, NORMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        (data[0], indicator[0]),
        (SLONG_SENTINEL, INDICATOR_SENTINEL)
    );

    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "SQLGetData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A bound interval column's fetch conversion uses the ARD
/// `SQL_DESC_DATETIME_INTERVAL_PRECISION`/`SQL_DESC_PRECISION` overrides, as
/// the `SQLGetData` `SQL_C_DEFAULT` path does.
#[test]
fn fetch_bound_interval_uses_ard_precision() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    // Leading precision 1 rejects the three-digit YEAR interval.
    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT,
            1,
            0,
        ),
        SQL_SUCCESS
    );
    // Set the seconds precision before binding: a type-attribute write after
    // `SQL_DESC_DATA_PTR` clears the effective data pointer.
    assert_eq!(
        set_desc_field_numeric(ard, 1, SQL_DESC_PRECISION as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );
    let mut data = [0u8; 28];
    let mut indicator: SQLLEN = 0;
    // SAFETY: the fixed 28-byte SQL_INTERVAL_STRUCT buffer outlives the binding.
    let bound = unsafe {
        SQLBindCol(
            stmt,
            1,
            SQL_C_DEFAULT,
            data.as_mut_ptr().cast(),
            28,
            &mut indicator,
        )
    };
    assert_eq!(bound, SQL_SUCCESS);

    execute(stmt, INTERVAL_SQL_YEAR_QUERY);
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22015",
        "ARD leading precision 1 overflows three digits",
    );

    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT,
            3,
            0,
        ),
        SQL_SUCCESS
    );
    execute(stmt, INTERVAL_SQL_YEAR_QUERY);
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(indicator, 28);
    assert_eq!(u32::from_le_bytes(data[8..12].try_into().unwrap()), 123);

    execute(stmt, INTERVAL_SQL_SECOND_QUERY);
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01S07",
        "ARD seconds precision 2 truncates the fraction",
    );
    assert_eq!(indicator, 28);
    assert_eq!(
        u32::from_le_bytes(data[24..28].try_into().unwrap()),
        160_000_000
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
