// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: static-cursor bookmarks (ADR 0010 decision 12).
//!
//! The replay tier covers the capture scenarios whose outcome matches flex.
//! This file pins the reference behavior the capture contradicts (the
//! documented deviations in `docs/tracking/items/`) plus the fixed-bookmark and
//! truncation paths the replayed scenarios do not assert directly.

use std::ffi::c_void;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const STATIC_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const MANY_QUERY: &[u8] = b"select n from many_rows\0";
const SQL_ALL_TYPES: SQLSMALLINT = 0;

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

fn exec_query(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = STATIC_QUERY.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn open(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    stmt
}

fn fixed_bookmark_cell(value: u32) -> Box<[u8; 4]> {
    Box::new(value.to_le_bytes())
}

fn exec_many(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = MANY_QUERY.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

/// Count the sidecar `FetchRequest`s recorded in the report.
fn request_fetch_count(config: &SidecarConfig) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| *line == "request fetch")
        .count()
}

/// The `start_row` values of the sidecar `FetchRequest`s in report order.
fn fetch_start_rows(config: &SidecarConfig) -> Vec<u64> {
    config
        .reported()
        .lines()
        .filter_map(|line| {
            let (_, start) = line.strip_prefix("fetch ")?.split_once("start_row=")?;
            start.trim().parse::<u64>().ok()
        })
        .collect()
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

#[test]
fn fixed_bookmarks_roundtrip_through_bind_and_fetch_scroll() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);

    let mut bookmark = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK cell, and the caller
    // keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_BOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                0,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );

    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(indicator, 4);
    assert_eq!(u32::from_le_bytes(bookmark), 1);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(u32::from_le_bytes(bookmark), 2);

    let mut bookmark_cell = fixed_bookmark_cell(2);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0), SQL_SUCCESS);
    assert_eq!(u32::from_le_bytes(bookmark), 2);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2"));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn extended_fetch_takes_the_fixed_bookmark_by_value() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);

    // SQLExtendedFetch ignores the bookmark pointer and reads FetchOffset.
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_BOOKMARK as SQLUSMALLINT, 2),
        SQL_SUCCESS,
        "extended bookmark fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2"));

    // A non-positive FetchOffset is an invalid bookmark.
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_BOOKMARK as SQLUSMALLINT, 0),
        SQL_ERROR
    );
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("HY111"),
        "zero extended bookmark"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn variable_bookmarks_read_bytes_and_warn_on_truncation() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 2), SQL_SUCCESS);
    assert_eq!(exec_query(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // A whole variable bookmark is eight little-endian bytes.
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 0, SQL_C_VARBOOKMARK, 8);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(bytes, 1u64.to_le_bytes().to_vec());

    // A shorter read keeps the prefix and warns 01004 after a fresh fetch.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 0, SQL_C_VARBOOKMARK, 4);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(indicator, 8);
    assert_eq!(bytes, 2u64.to_le_bytes()[..4].to_vec());

    // A non-bookmark C target on column 0 is HY003.
    assert_eq!(get_data_bytes(stmt, 0, SQL_C_CHAR, 32).0, SQL_ERROR);
    assert!(diagnostics(SQL_HANDLE_STMT, stmt).contains("HY003"));

    assert_eq!(fetch(stmt), SQL_NO_DATA);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bookmark_gates_follow_the_reference_not_the_capture() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // Bookmarks off: column 0 is an invalid descriptor index.
    let off = open(dbc);
    assert_eq!(
        set_attribute(off, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(off), SQL_SUCCESS);
    let mut target = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    // SAFETY: the caller keeps the target and indicator alive.
    assert_eq!(
        unsafe {
            SQLBindCol(
                off,
                0,
                SQL_C_VARBOOKMARK,
                target.as_mut_ptr().cast::<c_void>(),
                8,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, off).contains("07009"));
    expect_success(free_handle(SQL_HANDLE_STMT, off), "free off STMT");

    // VARIABLE rejects a fixed C target; FIXED rejects a variable one.
    let variable = open(dbc);
    assert_eq!(
        set_attribute(variable, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(variable, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
    // SAFETY: the caller keeps the target and indicator alive.
    assert_eq!(
        unsafe {
            SQLBindCol(
                variable,
                0,
                SQL_C_BOOKMARK,
                target.as_mut_ptr().cast::<c_void>(),
                0,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, variable).contains("07006"));
    // SAFETY: the caller keeps the target and indicator alive.
    assert_eq!(
        unsafe {
            SQLBindCol(
                variable,
                0,
                SQL_C_VARBOOKMARK,
                target.as_mut_ptr().cast::<c_void>(),
                4,
                &mut indicator,
            )
        },
        SQL_ERROR,
        "a short variable-bookmark buffer is HY090"
    );
    assert!(diagnostics(SQL_HANDLE_STMT, variable).contains("HY090"));

    let fixed = open(dbc);
    assert_eq!(
        set_attribute(fixed, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(fixed, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    // SAFETY: the caller keeps the target and indicator alive.
    assert_eq!(
        unsafe {
            SQLBindCol(
                fixed,
                0,
                SQL_C_VARBOOKMARK,
                target.as_mut_ptr().cast::<c_void>(),
                8,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, fixed).contains("07006"));
    expect_success(free_handle(SQL_HANDLE_STMT, fixed), "free fixed STMT");

    // A forward-only cursor writes SQL_NULL_DATA for a bound bookmark column.
    let forward = open(dbc);
    assert_eq!(
        set_attribute(forward, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
    // SAFETY: the caller keeps the target and indicator alive.
    assert_eq!(
        unsafe {
            SQLBindCol(
                forward,
                0,
                SQL_C_VARBOOKMARK,
                target.as_mut_ptr().cast::<c_void>(),
                8,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(forward),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, forward)
    );
    assert_eq!(fetch(forward), SQL_SUCCESS);
    assert_eq!(indicator, SQL_NULL_DATA);

    // The orientation gate runs before the bookmark is read: bookmarks on but
    // forward-only is HY106 even with no pointer set.
    assert_eq!(fetch_scroll(forward, SQL_FETCH_BOOKMARK, 0), SQL_ERROR);
    assert!(diagnostics(SQL_HANDLE_STMT, forward).contains("HY106"));
    expect_success(free_handle(SQL_HANDLE_STMT, forward), "free forward STMT");

    // Setting the mode on an open cursor is 24000 before the value check.
    let open_cursor = open(dbc);
    assert_eq!(
        set_attribute(open_cursor, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_query(open_cursor), SQL_SUCCESS);
    assert_eq!(
        set_attribute(open_cursor, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, open_cursor).contains("24000"));
    assert_eq!(
        set_attribute(open_cursor, SQL_ATTR_USE_BOOKMARKS, 99),
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, open_cursor).contains("24000"));

    for stmt in [variable, open_cursor] {
        expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    }
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn host_local_catalog_pages_carry_bookmarks() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );

    let mut bookmark = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK cell, and the caller
    // keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_BOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                0,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );

    // SQLGetTypeInfo is the only host-local result set; its buffered page
    // reports the same 1-based bookmarks a sidecar snapshot does.
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 4);
    assert_eq!(u32::from_le_bytes(bookmark), 1);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("wvarchar"));

    // SQL_FETCH_BOOKMARK positions at row 3 from the buffered page.
    let mut bookmark_cell = fixed_bookmark_cell(3);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS,
        "catalog bookmark fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(u32::from_le_bytes(bookmark), 3);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("bit"));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn sidecar_catalog_pages_carry_bookmarks() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );

    let mut bookmark = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK cell, and the caller
    // keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_BOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                0,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 4);
    assert_eq!(u32::from_le_bytes(bookmark), 1);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("wvarchar"));

    // SQL_FETCH_BOOKMARK positions at row 3 from the buffered 15-row catalog
    // page.
    let mut bookmark_cell = fixed_bookmark_cell(3);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS,
        "catalog bookmark fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(u32::from_le_bytes(bookmark), 3);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("bit"));

    let reported = config.reported();
    assert!(
        reported.lines().any(|line| line == "request get_type_info"),
        "the sidecar catalog must be requested: {reported}"
    );
    assert!(
        !reported.lines().any(|line| line.starts_with("fetch ")),
        "the bookmark fetch is served from the buffered catalog page: {reported}"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn non_off_bookmarks_without_capability_is_hyc00() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("no-bookmarks");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_ERROR
    );
    assert!(diagnostics(SQL_HANDLE_STMT, stmt).contains("HYC00"));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bookmark_descriptor_record_is_exposed_on_the_static_cursor() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The bookmark record is virtual: it is not a result column.
    let (return_code, count) = num_result_cols(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 1);

    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 0, 32, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some(""));
    assert_eq!(name_length, 0);
    assert_eq!(data_type, -2);
    assert_eq!(column_size, 8);
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, 1);

    assert_eq!(
        col_attribute_numeric(stmt, 0, SQL_DESC_TYPE),
        (SQL_SUCCESS, -2)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 0, SQL_DESC_OCTET_LENGTH),
        (SQL_SUCCESS, 8)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 0, SQL_DESC_COUNT),
        (SQL_SUCCESS, 1)
    );

    let (return_code, ird) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        get_desc_field_numeric(ird, 0, SQL_DESC_OCTET_LENGTH as SQLSMALLINT),
        (SQL_SUCCESS, 8)
    );
    assert_eq!(
        get_desc_field_numeric(ird, 0, SQL_DESC_TYPE as SQLSMALLINT),
        (SQL_SUCCESS, -2)
    );

    let mut record_name = [0xFFu8; 32];
    let mut record_name_length: SQLSMALLINT = -1;
    let mut record_type: SQLSMALLINT = 0;
    let mut sub_type: SQLSMALLINT = -1;
    let mut length: SQLLEN = -1;
    let mut precision: SQLSMALLINT = -1;
    let mut scale: SQLSMALLINT = -1;
    let mut record_nullable: SQLSMALLINT = -1;
    let record_name_buffer_length = record_name.len() as SQLSMALLINT;
    assert_eq!(
        get_desc_rec(
            ird,
            0,
            Some(&mut record_name[..]),
            record_name_buffer_length,
            Some(&mut record_name_length),
            Some(&mut record_type),
            Some(&mut sub_type),
            Some(&mut length),
            Some(&mut precision),
            Some(&mut scale),
            Some(&mut record_nullable),
        ),
        SQL_SUCCESS
    );
    assert_eq!(record_type, -2);
    assert_eq!(sub_type, 0);
    assert_eq!(length, 8);
    assert_eq!(precision, 0);
    assert_eq!(scale, 0);
    assert_eq!(record_nullable, 1);
    assert_eq!(record_name_length, 0);
    assert_eq!(record_name[0], 0);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bookmark_descriptor_record_bind_and_fetch_still_work() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );

    let mut bookmark = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a variable bookmark is an 8-byte SQL_C_VARBOOKMARK cell, and the
    // caller keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_VARBOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                8,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The ARD record 0 is the SQLBindCol(0) binding, with both pointer fields
    // holding the same StrLen_or_IndPtr address.
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_TYPE as SQLSMALLINT),
        (SQL_SUCCESS, -2)
    );
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_OCTET_LENGTH as SQLSMALLINT),
        (SQL_SUCCESS, 8)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_SUCCESS, true)
    );
    let mut indicator_field: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    assert_eq!(
        unsafe {
            SQLGetDescField(
                ard,
                0,
                SQL_DESC_INDICATOR_PTR as SQLSMALLINT,
                (&mut indicator_field as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(indicator_field, (&mut indicator as *mut SQLLEN).cast());
    let mut octet_length_field: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    assert_eq!(
        unsafe {
            SQLGetDescField(
                ard,
                0,
                SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT,
                (&mut octet_length_field as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(octet_length_field, indicator_field);
    assert_eq!(
        col_attribute_numeric(stmt, 0, SQL_DESC_COUNT),
        (SQL_SUCCESS, 1)
    );

    // SQLFetchScroll writes row 1's little-endian bookmark, SQLFetch row 2's.
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "fetch scroll: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(indicator, 8);
    assert_eq!(u64::from_le_bytes(bookmark), 1);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(u64::from_le_bytes(bookmark), 2);
    // The mock keeps one active cursor per connection, so release this
    // statement before the fixed-mode one executes.
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // A fixed-mode statement reads the fixed C target and four-byte length.
    let fixed = open(dbc);
    assert_eq!(
        set_attribute(fixed, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(fixed, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    let mut fixed_bookmark = [0u8; 4];
    let mut fixed_indicator: SQLLEN = 0;
    // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK cell, and the caller
    // keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                fixed,
                0,
                SQL_C_BOOKMARK,
                fixed_bookmark.as_mut_ptr().cast::<c_void>(),
                4,
                &mut fixed_indicator,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(fixed),
        SQL_SUCCESS,
        "fixed exec: {}",
        diagnostics(SQL_HANDLE_STMT, fixed)
    );
    let (return_code, fixed_ard) = get_stmt_attr_handle(fixed, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        get_desc_field_numeric(fixed_ard, 0, SQL_DESC_TYPE as SQLSMALLINT),
        (SQL_SUCCESS, -18)
    );
    assert_eq!(
        get_desc_field_numeric(fixed_ard, 0, SQL_DESC_OCTET_LENGTH as SQLSMALLINT),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(fetch(fixed), SQL_SUCCESS);
    assert_eq!(fixed_indicator, 4);
    assert_eq!(u32::from_le_bytes(fixed_bookmark), 1);

    expect_success(free_handle(SQL_HANDLE_STMT, fixed), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bookmark_record_zero_data_ptr_written_while_off_does_not_fetch() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );

    // The implicit ARD record 0 exists with bookmarks off; the write is stored
    // but is not an active fetch binding.
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut cell = [0xAAu8; 8];
    let mut indicator: SQLLEN = 1234;
    assert_eq!(
        set_desc_field_pointer(
            ard,
            0,
            SQL_DESC_INDICATOR_PTR as SQLSMALLINT,
            Some((&mut indicator as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_pointer(
            ard,
            0,
            SQL_DESC_DATA_PTR as SQLSMALLINT,
            Some(cell.as_mut_ptr().cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_SUCCESS, true)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_SUCCESS, true)
    );
    // The record count never includes the bookmark record.
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_COUNT as SQLSMALLINT),
        (SQL_SUCCESS, 0)
    );

    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "fetch scroll: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // No column-0 cell was written while the mode is off.
    assert_eq!(cell, [0xAAu8; 8]);
    assert_eq!(indicator, 1234);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A null-target `SQLBindCol(0)` releases the bookmark binding even when
/// `StrLen_or_IndPtr` is non-null: column 0 has no indicator-only binding.
#[test]
fn bookmark_null_target_releases_the_binding() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );

    let mut bookmark = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a variable bookmark is an 8-byte SQL_C_VARBOOKMARK cell, and the
    // caller keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_VARBOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                8,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(u64::from_le_bytes(bookmark), 1);

    // A null target releases the bookmark binding even with a non-null
    // indicator pointer.
    // SAFETY: the statement is live and the null target releases the binding.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_VARBOOKMARK,
                std::ptr::null_mut(),
                8,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );
    bookmark = [0xAAu8; 8];
    indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        bookmark, [0xAAu8; 8],
        "the released bookmark buffer is not written"
    );
    assert_eq!(
        indicator, 77,
        "the released bookmark indicator is not written"
    );

    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_SUCCESS, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_SUCCESS, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 0, SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT),
        (SQL_SUCCESS, false)
    );
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_COUNT as SQLSMALLINT),
        (SQL_SUCCESS, 0)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A bookmark outside the buffered execute page requests one page by
/// bookmark; the reply buffers that page for the following `SQLFetch`.
#[test]
fn bookmark_outside_the_buffered_page_fetches_by_bookmark_once() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1), SQL_SUCCESS);
    assert_eq!(
        exec_many(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut bookmark_cell = fixed_bookmark_cell(750);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );

    // Rows 1..=500 are buffered from the execute reply; bookmark 750 is
    // outside that page, so the host sends one bookmark request, which the
    // mock reports as start_row=0.
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS,
        "bookmark fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![0]);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("750"));

    // The bookmark reply buffers page 750..=1249, so row 751 is local.
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "row 751: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![0]);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("751"));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A bookmark rowset spanning the buffered page serves its buffered head and
/// requests the missing tail by absolute `start_row`, not by bookmark.
#[test]
fn bookmark_rowset_spanning_the_buffered_page_requests_the_missing_tail() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 600),
        SQL_SUCCESS
    );
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_many(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut bookmark_cell = fixed_bookmark_cell(3);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );

    // Bookmark 3 is in the buffered page 1..=500: rows 3..=500 come from the
    // page and the missing tail requests absolute start_row=501.
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS,
        "bookmark rowset fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetched, 600);
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("3"));

    // Row 499 of the rowset is snapshot row 501 from the requested tail page.
    assert_eq!(
        set_pos(
            stmt,
            499,
            SQL_POSITION as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_SUCCESS,
        "position: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("501"));
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A bookmark rowset wholly inside the buffered execute page sends no request.
#[test]
fn bookmark_rowset_inside_the_buffered_page_sends_no_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = open(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 10),
        SQL_SUCCESS
    );
    let mut fetched: SQLULEN = 0;
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_many(stmt),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut bookmark_cell = fixed_bookmark_cell(3);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );

    // Bookmark 3 with rowset 10 covers rows 3..=12, all in page 1..=500.
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 0),
        SQL_SUCCESS,
        "bookmark rowset fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetched, 10);
    assert_eq!(request_fetch_count(&config), 0);
    assert!(fetch_start_rows(&config).is_empty());
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("3"));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
