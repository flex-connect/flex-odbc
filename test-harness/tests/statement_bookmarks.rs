//! SDK conformance: static-cursor bookmarks (ADR 0010 decision 12).
//!
//! The replay tier covers the capture scenarios whose outcome matches flex.
//! This file pins the reference behavior the capture contradicts (the
//! documented deviations in `docs/deferred.md`) plus the fixed-bookmark and
//! truncation paths the replayed scenarios do not assert directly.

use std::ffi::c_void;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const STATIC_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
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
    assert_eq!(text.as_deref(), Some("nvarchar"));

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
    assert_eq!(text.as_deref(), Some("decimal"));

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
