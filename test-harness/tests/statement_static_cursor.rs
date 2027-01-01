//! SDK conformance: the additive static-cursor wire model (ADR 0010 decision 3).
//!
//! These tests drive the host through the FFI and observe the mock's report
//! lines: capability negotiation both ways, `static_cursor`/`row_limit` on
//! execute, position-addressed fetch pages with `row_count`/`first_row`,
//! bounded pages, snapshot replacement/release, and malformed snapshot
//! rejection, plus the `SQLFetchScroll` orientation and `SQLGetInfo` cursor
//! surface. A host-built `SQLGetTypeInfo` catalog is served locally without a
//! sidecar fetch. `SQLExtendedFetch` shares the positioning engine; its own
//! row-diagnostic rules are covered in `statement_extended_fetch`.

#![allow(clippy::too_many_lines)]

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::SQL_C_SLONG;
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const SQL_ALL_TYPES: SQLSMALLINT = 0;

const STATIC_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const MANY_QUERY: &[u8] = b"select n from many_rows\0";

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

fn get_uinteger(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is the width
    // the cursor attributes use.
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

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, value: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, 0) }
}

fn bind_slong(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    data: *mut c_void,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the binding
    // is in effect and sizes them for the rowset.
    unsafe { SQLBindCol(stmt, column, SQL_C_SLONG, data, 0, indicator) }
}

fn exec_direct_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn info_u32(dbc: SQLHDBC, info_type: SQLUSMALLINT) -> (SQLRETURN, u32, SQLSMALLINT) {
    let (return_code, bytes, length) = get_info(dbc, info_type, 4, false);
    let value = bytes
        .get(..4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .unwrap_or(0);
    (return_code, value, length)
}

fn fetch_scroll_orientation(stmt: SQLHSTMT, orientation: SQLSMALLINT) -> SQLRETURN {
    fetch_scroll(stmt, orientation, 0)
}

fn info_u16(dbc: SQLHDBC, info_type: SQLUSMALLINT) -> (SQLRETURN, u16, SQLSMALLINT) {
    let (return_code, bytes, length) = get_info(dbc, info_type, 2, false);
    let value = bytes
        .get(..2)
        .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
        .unwrap_or(0);
    (return_code, value, length)
}

fn free_all(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Discard the report lines written so far so each section asserts on its own
/// sidecar traffic.
fn clear_report(config: &SidecarConfig) {
    drop(std::fs::remove_file(&config.report));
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
fn statement_static_cursor() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- capability negotiated on, static execute, row_limit bounds --------
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS,
        "the default mock advertises static cursors"
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CURSOR_TYPE),
        (SQL_SUCCESS, SQL_CURSOR_STATIC as SQLUINTEGER)
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);

    let reported = config.reported();
    assert!(
        reported
            .lines()
            .any(|line| line.contains("static_cursor=1 row_limit=3")),
        "the static request and row limit were not sent: {reported}"
    );
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("static_snapshot") && line.ends_with("row_count=3")),
        "the mock did not bound the snapshot to the row limit: {reported}"
    );

    // The host still trims and the snapshot ends after the three rows.
    for _ in 0..3 {
        assert_eq!(fetch(stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free static STMT");

    // --- the prepared execute path carries the same static request ---------
    clear_report(&config);
    let (stmt_return, prepared_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(prepared_stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(prepared_stmt, SQL_ATTR_MAX_ROWS, 2),
        SQL_SUCCESS
    );
    let mut prepared_text = STATIC_QUERY.to_vec();
    assert_eq!(
        prepare(prepared_stmt, Some(prepared_text.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(execute(prepared_stmt), SQL_SUCCESS);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("execute") && line.contains("static_cursor=1 row_limit=2")),
        "the prepared execute did not carry the static request"
    );
    for _ in 0..2 {
        assert_eq!(fetch(prepared_stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(prepared_stmt), SQL_NO_DATA);
    expect_success(
        free_handle(SQL_HANDLE_STMT, prepared_stmt),
        "free prepared STMT",
    );

    // --- a forward-only cursor keeps the existing request shape -------------
    clear_report(&config);
    let (stmt_return, forward_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(forward_stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_FORWARD_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(forward_stmt, SQL_ATTR_MAX_ROWS, 0),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(forward_stmt, STATIC_QUERY), SQL_SUCCESS);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.contains("static_cursor=0")),
        "a forward-only execute must not request a static snapshot"
    );
    for _ in 0..6 {
        assert_eq!(fetch(forward_stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(forward_stmt), SQL_NO_DATA);

    // The SQLGetInfo cursor surface reflects the advertised capability
    // (ADR 0010 section 8).
    assert_eq!(
        info_u32(dbc, SQL_SCROLL_OPTIONS),
        (SQL_SUCCESS, SQL_SO_FORWARD_ONLY | SQL_SO_STATIC, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_SCROLL_CONCURRENCY),
        (SQL_SUCCESS, SQL_SCCO_READ_ONLY, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_FETCH_DIRECTION),
        (
            SQL_SUCCESS,
            SQL_FD_FETCH_NEXT
                | SQL_FD_FETCH_FIRST
                | SQL_FD_FETCH_LAST
                | SQL_FD_FETCH_PRIOR
                | SQL_FD_FETCH_ABSOLUTE
                | SQL_FD_FETCH_RELATIVE
                | SQL_FD_FETCH_BOOKMARK,
            4
        )
    );
    assert_eq!(info_u32(dbc, SQL_STATIC_SENSITIVITY), (SQL_SUCCESS, 0, 4));
    // Standard sqlext.h bits: NEXT|ABSOLUTE|RELATIVE|BOOKMARK|POS_POSITION.
    // A static cursor always advertises POS_POSITION; without positioned
    // updates it advertises no update/delete/refresh/lock bits and no
    // sensitivity bits.
    assert_eq!(
        info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES1),
        (SQL_SUCCESS, 0x0000_020F, 4)
    );
    // READ_ONLY_CONCURRENCY|MAX_ROWS_SELECT|MAX_ROWS_CATALOG|CRC_EXACT.
    assert_eq!(
        info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES2),
        (SQL_SUCCESS, 0x0000_2881, 4)
    );
    assert_eq!(
        info_u16(dbc, SQL_CURSOR_COMMIT_BEHAVIOR),
        (SQL_SUCCESS, SQL_CB_PRESERVE, 2)
    );
    assert_eq!(
        info_u16(dbc, SQL_CURSOR_ROLLBACK_BEHAVIOR),
        (SQL_SUCCESS, SQL_CB_PRESERVE, 2)
    );
    let (return_code, bytes, length) = get_info(dbc, SQL_ROW_UPDATES, 256, false);
    assert_eq!(
        (return_code, &bytes[..1], length),
        (SQL_SUCCESS, &b"N"[..], 1)
    );

    free_all(env, dbc, forward_stmt);

    // --- the capability is absent: substitution and no static frame --------
    clear_report(&config);
    config.set_mode("no-static-cursor");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01S02",
        "static cursor substituted without sidecar support",
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CURSOR_TYPE),
        (SQL_SUCCESS, SQL_CURSOR_FORWARD_ONLY as SQLUINTEGER)
    );

    // The capability also gates the scrollable/sensitive requests with HYC00
    // (ADR 0010 decision 2) and the SQLGetInfo cursor values.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_SCROLLABLE, SQL_SCROLLABLE),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "SQL_SCROLLABLE without sidecar support",
    );
    assert_eq!(
        set_attribute(
            stmt,
            SQL_ATTR_CURSOR_SENSITIVITY,
            SQL_SENSITIVITY_INSENSITIVE
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "insensitive cursor without sidecar support",
    );
    assert_eq!(
        info_u32(dbc, SQL_SCROLL_OPTIONS),
        (SQL_SUCCESS, SQL_SO_FORWARD_ONLY, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_FETCH_DIRECTION),
        (SQL_SUCCESS, SQL_FD_FETCH_NEXT, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES1),
        (SQL_SUCCESS, 0, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES2),
        (SQL_SUCCESS, 0, 4)
    );
    assert_eq!(
        info_u32(dbc, SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1),
        (SQL_SUCCESS, SQL_CA1_NEXT, 4)
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    // The effective cursor is forward-only, so a non-NEXT orientation is
    // HY106 even though the sidecar omits static support.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_PRIOR), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY106",
        "non-NEXT orientation on the effective forward-only cursor",
    );
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_NEXT), SQL_SUCCESS);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.contains("static_cursor=0")),
        "an unsupported sidecar must never receive a static request"
    );
    assert!(
        !config
            .reported()
            .lines()
            .any(|line| line.starts_with("static_snapshot")),
        "an unsupported sidecar must not materialize a snapshot"
    );
    free_all(env, dbc, stmt);
    config.clear_mode();

    // --- start_row page slicing over a bounded snapshot --------------------
    clear_report(&config);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 500),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    let reported = config.reported();
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("static_snapshot") && line.ends_with("row_count=1250")),
        "the 1250-row snapshot was not reported: {reported}"
    );
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=501")),
        "the second page did not start at row 501: {reported}"
    );
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=1001")),
        "the third page did not start at row 1001: {reported}"
    );

    // --- a later execute replaces the retained snapshot --------------------
    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    // The row array size is still 500, so the six-row page arrives in one
    // fetch and the next fetch is past the end.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);
    // If the six-row snapshot survived the re-execute, this fetch would come
    // back empty; the new 1250-row snapshot answers row 501 instead.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // --- freeing the statement releases its snapshot ----------------------
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free static STMT");
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("free_stmt")),
        "free_stmt did not reach the sidecar"
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free static DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free static ENV");

    // --- a static catalog result pages by absolute row ---------------------
    clear_report(&config);
    // The mock's `columns-batches` mode pads SQLColumns to 502 rows.
    config.set_mode("columns-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, catalog_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(catalog_stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(catalog_stmt, SQL_ATTR_ROW_ARRAY_SIZE, 500),
        SQL_SUCCESS
    );
    assert_eq!(
        columns(
            catalog_stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    // The mock's SQLColumns list has 502 rows: a 500-row page then a
    // two-row page requested at absolute row 501.
    assert_eq!(fetch(catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(catalog_stmt), SQL_NO_DATA);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=501")),
        "the static catalog page did not start at row 501"
    );
    expect_success(
        free_handle(SQL_HANDLE_STMT, catalog_stmt),
        "free static catalog STMT",
    );

    // A forward-only catalog result keeps the next-page request.
    clear_report(&config);
    let (stmt_return, forward_catalog_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(forward_catalog_stmt, SQL_ATTR_ROW_ARRAY_SIZE, 500),
        SQL_SUCCESS
    );
    assert_eq!(
        columns(
            forward_catalog_stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(forward_catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(forward_catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(forward_catalog_stmt), SQL_NO_DATA);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=0")),
        "a forward-only catalog fetch must keep start_row=0"
    );
    free_all(env, dbc, forward_catalog_stmt);
    config.clear_mode();

    // --- malformed snapshot replies are HY000 ------------------------------
    for mode in ["static-malformed-row-count", "static-malformed-first-row"] {
        clear_report(&config);
        config.set_mode(mode);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_ERROR, "{mode}");
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", mode);
        free_all(env, dbc, stmt);
        config.clear_mode();
    }
}

/// A static cursor over the host-built `SQLGetTypeInfo` catalog serves every
/// orientation from the buffered page and never sends a `FetchRequest`.
#[test]
fn static_host_catalog_is_served_locally() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );

    // The catalog and its fetches are host-local: nothing reaches the mock.
    clear_report(&config);
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);

    // `SQL_ALL_TYPES` orders the eighteen basic types in DATA_TYPE order,
    // starting with wvarchar.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("wvarchar"))
    );

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 4), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("bigint"))
    );

    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_LAST), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("timestamp"))
    );

    // Past the end is SQL_NO_DATA, and FIRST recovers.
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 19), SQL_NO_DATA);
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);

    let reported = config.reported();
    assert!(
        !reported.lines().any(|line| line.starts_with("fetch")),
        "a host-built catalog must not request a sidecar page: {reported}"
    );
    assert!(
        !reported.lines().any(|line| line == "request get_type_info"),
        "a host-built catalog must not send get_type_info: {reported}"
    );
    free_all(env, dbc, stmt);
}

/// With the mock's default `supports_type_info` advertisement, a static cursor
/// over `SQLGetTypeInfo` requests the sidecar catalog once; the 15-row page is
/// fully buffered, so every orientation is served without a `FetchRequest`.
#[test]
fn static_sidecar_catalog_is_served_by_the_sidecar() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );

    clear_report(&config);
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);

    // The mock's ODBC 3.x table starts with wvarchar and has fifteen rows.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("wvarchar"))
    );

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 4), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("bigint"))
    );

    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_LAST), SQL_SUCCESS);
    let (return_code, name, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, name.as_deref()),
        (SQL_SUCCESS, Some("timestamp"))
    );

    // Past the end is SQL_NO_DATA, and FIRST recovers.
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 16), SQL_NO_DATA);
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);

    let reported = config.reported();
    assert!(
        reported.lines().any(|line| line == "request get_type_info"),
        "the sidecar catalog must be requested: {reported}"
    );
    assert!(
        !reported.lines().any(|line| line.starts_with("fetch ")),
        "the 15-row catalog page is fully buffered: {reported}"
    );
    free_all(env, dbc, stmt);
}

/// `SQL_RD_OFF` on a static cursor updates the row statuses, rows fetched, and
/// `SQL_ATTR_ROW_NUMBER` while skipping every bound-column write.
#[test]
fn retrieve_data_off_fetch_scroll() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2), SQL_SUCCESS);
    let mut statuses = [0xFFFFu16; 2];
    let mut fetched: SQLULEN = 99;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, statuses.as_mut_ptr().cast(),),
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
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );

    const SLONG_SENTINEL: i32 = 0x7F7F_7F7F;
    const INDICATOR_SENTINEL: SQLLEN = -99_999;
    let mut data = [SLONG_SENTINEL; 2];
    let mut indicators = [INDICATOR_SENTINEL; 2];
    assert_eq!(
        bind_slong(stmt, 1, data.as_mut_ptr().cast(), indicators.as_mut_ptr(),),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);

    statuses = [0xFFFF; 2];
    fetched = 99;
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_NEXT), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (2, [SQL_ROW_SUCCESS; 2]));
    assert_eq!(
        data, [SLONG_SENTINEL; 2],
        "the bound data buffer was written"
    );
    assert_eq!(
        indicators, [INDICATOR_SENTINEL; 2],
        "the bound indicator buffers were written"
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));

    statuses = [0xFFFF; 2];
    fetched = 99;
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 3), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (2, [SQL_ROW_SUCCESS; 2]));
    assert_eq!(
        data, [SLONG_SENTINEL; 2],
        "the bound data buffer was written"
    );
    assert_eq!(
        indicators, [INDICATOR_SENTINEL; 2],
        "the bound indicator buffers were written"
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 3));

    free_all(env, dbc, stmt);
}

#[test]
fn get_info_static_cursor_bulk_bits() {
    // All masks are the standard sqlext.h SQL_CA1_*/SQL_CA2_* values. The
    // static+positioned-update gate is `supports_static_cursor &&
    // supports_set_pos`: only then do ROW_UPDATES ("Y"), the sensitivity bits
    // (SQL_SS_UPDATES|SQL_SS_DELETIONS = 0x6 in both the InfoType and A2), and
    // the two extra lock bits appear.
    struct Case {
        mode: &'static str,
        flag: Option<&'static str>,
        static_a1: u32,
        static_a2: u32,
        row_updates: &'static [u8],
        sensitivity: u32,
        scroll_concurrency: u32,
    }
    let cases = [
        Case {
            mode: "bulk",
            flag: None,
            static_a1: 0x000F_1FCF,
            static_a2: 0x0000_28E3,
            row_updates: b"Y",
            sensitivity: 0x6,
            scroll_concurrency: 0x3,
        },
        Case {
            mode: "bulk",
            flag: Some("MOCK_SIDECAR_BULK_NO_SET_POS"),
            static_a1: 0x0008_020F,
            static_a2: 0x0000_2881,
            row_updates: b"N",
            sensitivity: 0,
            scroll_concurrency: 0x1,
        },
        Case {
            mode: "no-bookmarks",
            flag: None,
            static_a1: 0x0000_0207,
            static_a2: 0x0000_2881,
            row_updates: b"N",
            sensitivity: 0,
            scroll_concurrency: 0x1,
        },
        Case {
            mode: "set-pos",
            flag: None,
            static_a1: 0x0000_1FCF,
            static_a2: 0x0000_28E3,
            row_updates: b"Y",
            sensitivity: 0x6,
            scroll_concurrency: 0x3,
        },
        Case {
            mode: "default",
            flag: None,
            static_a1: 0x0000_020F,
            static_a2: 0x0000_2881,
            row_updates: b"N",
            sensitivity: 0,
            scroll_concurrency: 0x1,
        },
        Case {
            mode: "no-static-cursor",
            flag: None,
            static_a1: 0,
            static_a2: 0,
            row_updates: b"N",
            sensitivity: 0,
            scroll_concurrency: 0x1,
        },
    ];

    for case in cases {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_mode(case.mode);
        if let Some(flag) = case.flag {
            config.set_env(flag, "1");
        }
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);
        let context = format!("mode {} flag {:?}", case.mode, case.flag);
        assert_eq!(
            info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES1),
            (SQL_SUCCESS, case.static_a1, 4),
            "static A1 {context}"
        );
        assert_eq!(
            info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES2),
            (SQL_SUCCESS, case.static_a2, 4),
            "static A2 {context}"
        );
        assert_eq!(
            info_u32(dbc, SQL_STATIC_SENSITIVITY),
            (SQL_SUCCESS, case.sensitivity, 4),
            "static sensitivity {context}"
        );
        assert_eq!(
            info_u32(dbc, SQL_SCROLL_CONCURRENCY),
            (SQL_SUCCESS, case.scroll_concurrency, 4),
            "scroll concurrency {context}"
        );
        let (return_code, bytes, length) = get_info(dbc, SQL_ROW_UPDATES, 64, false);
        assert_eq!(
            (return_code, &bytes[..1], length),
            (SQL_SUCCESS, case.row_updates, 1),
            "ROW_UPDATES {context}"
        );
        assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// A static cursor serves rows from its buffered page without sending a
/// `FetchRequest` per row; it requests a page only when the row leaves the
/// buffered page (PRF020-static-cursor-redundant-page, ADR 0010 decisions 3 and 9).
#[test]
fn static_cursor_buffered_page_serves_rows_without_fetch_requests() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1), SQL_SUCCESS);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_slong(stmt, 1, std::ptr::addr_of_mut!(data).cast(), &mut indicator,),
        SQL_SUCCESS
    );

    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);
    assert_eq!(
        request_fetch_count(&config),
        0,
        "the execute reply buffers the first page: {}",
        config.reported()
    );
    assert!(fetch_start_rows(&config).is_empty());

    // Rows 1..=500 are served from the buffered execute page.
    for row in 1..=500 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "row {row}");
        assert_eq!((data, indicator), (row, 4), "row {row}");
    }
    let requests = request_fetch_count(&config);
    assert_eq!(
        requests, 0,
        "buffered rows must not request a page (got {requests} requests)"
    );

    // Row 501 leaves the buffered page: exactly one request at absolute row 501.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((data, indicator), (501, 4));
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);

    // Rows 502..=1000 are served from the new 501..=1000 page.
    for row in 502..=1000 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "row {row}");
        assert_eq!(data, row, "row {row}");
    }
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);

    // Scrolling back to row 1 re-requests only that page; row 2 is buffered.
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 1), SQL_SUCCESS);
    assert_eq!(data, 1);
    assert_eq!(request_fetch_count(&config), 2);
    assert_eq!(fetch_start_rows(&config), vec![501, 1]);

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(data, 2);
    assert_eq!(request_fetch_count(&config), 2);

    // LAST requests row 1250 once; repeating LAST is served from the page.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_LAST), SQL_SUCCESS);
    assert_eq!(data, 1250);
    assert_eq!(request_fetch_count(&config), 3);
    assert_eq!(fetch_start_rows(&config), vec![501, 1, 1250]);

    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_LAST), SQL_SUCCESS);
    assert_eq!(data, 1250);
    assert_eq!(request_fetch_count(&config), 3);
    assert_eq!(fetch_start_rows(&config), vec![501, 1, 1250]);

    free_all(env, dbc, stmt);
}

/// A rowset that spans buffered pages requests only the page it does not
/// already hold, then serves the tail from the page that ends the snapshot.
#[test]
fn static_cursor_rowset_spanning_pages_requests_only_the_missing_page() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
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

    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);

    // FIRST fills rows 1..=500 from the buffered execute page and requests
    // only the missing tail page at absolute row 501.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);
    assert_eq!(fetched, 600);
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((return_code, value.as_deref()), (SQL_SUCCESS, Some("1")));

    // NEXT starts at row 601: rows 601..=1000 come from the buffered page and
    // the remaining rows request start_row=1001 (page 1001..=1250, ends the
    // snapshot).
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_NEXT), SQL_SUCCESS);
    assert_eq!(fetched, 600);
    assert_eq!(request_fetch_count(&config), 2);
    assert_eq!(fetch_start_rows(&config), vec![501, 1001]);
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((return_code, value.as_deref()), (SQL_SUCCESS, Some("601")));

    // NEXT starts at row 1201, covered by the buffered page that ends the
    // snapshot.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_NEXT), SQL_SUCCESS);
    assert_eq!(fetched, 50);
    assert_eq!(request_fetch_count(&config), 2);
    assert_eq!(fetch_start_rows(&config), vec![501, 1001]);
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((return_code, value.as_deref()), (SQL_SUCCESS, Some("1201")));

    // Past the snapshot: SQL_NO_DATA with no request.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_NEXT), SQL_NO_DATA);
    assert_eq!(request_fetch_count(&config), 2);
    assert_eq!(fetch_start_rows(&config), vec![501, 1001]);

    free_all(env, dbc, stmt);
}

/// A rowset that fits inside the buffered execute page sends no request.
#[test]
fn static_cursor_small_rowset_first_sends_no_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 10),
        SQL_SUCCESS
    );

    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);
    assert_eq!(request_fetch_count(&config), 0);
    assert!(fetch_start_rows(&config).is_empty());
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((return_code, value.as_deref()), (SQL_SUCCESS, Some("1")));

    free_all(env, dbc, stmt);
}

/// Refreshing an in-page current row updates the buffered row slot, so a
/// following fetch of that row returns the refreshed value without a request.
#[test]
fn static_cursor_refresh_in_page_returns_refreshed_value_without_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1), SQL_SUCCESS);
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_slong(stmt, 1, std::ptr::addr_of_mut!(data).cast(), &mut indicator,),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_STATUS_PTR,
            status.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );

    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((data, indicator), (1, 4));
    assert_eq!(request_fetch_count(&config), 0);

    data = 42;
    indicator = 0;
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_UPDATE as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_UPDATED]);
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_SUCCESS,
        "refresh: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS]);
    assert_eq!(data, 42);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 1), SQL_SUCCESS);
    assert_eq!((data, indicator), (42, 4));
    assert_eq!(
        request_fetch_count(&config),
        0,
        "the refreshed in-page row is served from the buffered page: {}",
        config.reported()
    );
    assert!(fetch_start_rows(&config).is_empty());

    free_all(env, dbc, stmt);
}

/// When `SQLSetPos(SQL_REFRESH)` refreshes a current row outside the buffered
/// page, the following fetch still requests the page covering that row.
#[test]
fn static_cursor_refresh_out_of_page_refetches_on_fetch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 600),
        SQL_SUCCESS
    );

    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);

    // FIRST spans pages: rows 1..=600 come from the execute page and a
    // request at 501; the buffer now holds page 501..=1000 while the current
    // row is row 1, outside that page.
    assert_eq!(fetch_scroll_orientation(stmt, SQL_FETCH_FIRST), SQL_SUCCESS);
    assert_eq!(request_fetch_count(&config), 1);
    assert_eq!(fetch_start_rows(&config), vec![501]);

    // Refresh the out-of-page current row: the reply replaces the current row
    // but does not load the 501..=1000 page.
    assert_eq!(
        set_pos(
            stmt,
            1,
            SQL_REFRESH as SQLUSMALLINT,
            SQL_LOCK_NO_CHANGE as SQLUSMALLINT,
        ),
        SQL_SUCCESS,
        "refresh: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // A rowset of 1 at absolute row 1 is not covered by the buffered page even
    // though the current row is 1: one request at start_row=1.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 1), SQL_SUCCESS);
    assert_eq!(request_fetch_count(&config), 2);
    assert_eq!(fetch_start_rows(&config), vec![501, 1]);
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((return_code, value.as_deref()), (SQL_SUCCESS, Some("1")));

    free_all(env, dbc, stmt);
}
