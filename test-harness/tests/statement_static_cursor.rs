//! SDK conformance: the additive static-cursor wire model (ADR 0010).
//!
//! These tests drive the host through the FFI and observe the mock's report
//! lines: capability negotiation both ways, `static_cursor`/`row_limit` on
//! execute, position-addressed fetch pages with `row_count`/`first_row`,
//! bounded pages, snapshot replacement/release, and malformed snapshot
//! rejection. The `SQLFetchScroll`/`SQLExtendedFetch` entrypoints and the
//! orientation engine are later slices.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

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

fn exec_direct_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn free_all(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Discard the report lines written so far so each section asserts on its own
/// sidecar traffic.
fn clear_report(config: &SidecarConfig) {
    let _ = std::fs::remove_file(&config.report);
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
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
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
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 100),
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
            .any(|line| line.starts_with("static_snapshot") && line.ends_with("row_count=250")),
        "the 250-row snapshot was not reported: {reported}"
    );
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=101")),
        "the second page did not start at row 101: {reported}"
    );
    assert!(
        reported
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=201")),
        "the third page did not start at row 201: {reported}"
    );

    // --- a later execute replaces the retained snapshot --------------------
    clear_report(&config);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    // The row array size is still 100, so the six-row page arrives in one
    // fetch and the next fetch is past the end.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(exec_direct_query(stmt, MANY_QUERY), SQL_SUCCESS);
    // If the six-row snapshot survived the re-execute, this fetch would come
    // back empty; the new 250-row snapshot answers row 101 instead.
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
    // The mock's `columns-batches` mode pads SQLColumns to 102 rows.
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
        set_attribute(catalog_stmt, SQL_ATTR_ROW_ARRAY_SIZE, 100),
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
    // The mock's SQLColumns list has 102 rows: a 100-row page then a
    // two-row page requested at absolute row 101.
    assert_eq!(fetch(catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(catalog_stmt), SQL_SUCCESS);
    assert_eq!(fetch(catalog_stmt), SQL_NO_DATA);
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("fetch") && line.ends_with("start_row=101")),
        "the static catalog page did not start at row 101"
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
        set_attribute(forward_catalog_stmt, SQL_ATTR_ROW_ARRAY_SIZE, 100),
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
