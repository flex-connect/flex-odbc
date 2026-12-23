// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLTables` catalog.
//!
//! The captured `sql_tables_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the sample
//! catalog's five columns and rows, the filter/wildcard/value-list semantics,
//! paging, and the direct-FFI state and failure paths: the open-cursor
//! `24000`, the cleared prepared state (`HY010`), invalid handles, a
//! sidecar-reported failure, and a transport failure.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const COLUMN_NAMES: [&str; 5] = [
    "TABLE_CAT",
    "TABLE_SCHEM",
    "TABLE_NAME",
    "TABLE_TYPE",
    "REMARKS",
];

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

fn no_filters() -> (FilterArg, FilterArg, FilterArg, FilterArg) {
    (
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    )
}

fn call_tables(
    stmt: SQLHSTMT,
    catalog: FilterArg,
    schema: FilterArg,
    table: FilterArg,
    table_type: FilterArg,
) -> SQLRETURN {
    tables(stmt, catalog, schema, table, table_type)
}

fn call_all_null(stmt: SQLHSTMT) -> SQLRETURN {
    let (catalog, schema, table, table_type) = no_filters();
    call_tables(stmt, catalog, schema, table, table_type)
}

fn call_table(stmt: SQLHSTMT, pattern: FilterArg) -> SQLRETURN {
    call_tables(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        pattern,
        FilterArg::null(),
    )
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 5] {
    let columns = [1_u16, 2, 3, 4, 5];
    let mut row: [Option<String>; 5] = [None, None, None, None, None];
    for (index, column) in columns.into_iter().enumerate() {
        let (return_code, text, indicator) = get_data(stmt, column, SQL_C_CHAR, 128);
        assert_eq!(return_code, SQL_SUCCESS, "column {column}");
        row[index] = if indicator == Some(SQL_NULL_DATA) {
            assert_eq!(text, None, "column {column} is NULL");
            None
        } else {
            Some(text.unwrap_or_else(|| panic!("column {column} has text")))
        };
    }
    row
}

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 5]> {
    let mut rows = Vec::new();
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                rows.push(read_row(stmt));
                assert!(
                    rows.len() <= MAX_FETCH_ROWS,
                    "SQLFetch returned more than {MAX_FETCH_ROWS} rows without SQL_NO_DATA"
                );
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    rows
}

fn expected(name: &str) -> [Option<String>; 5] {
    [
        Some("flex_odbc_test".to_owned()),
        Some("dbo".to_owned()),
        Some(name.to_owned()),
        Some("TABLE".to_owned()),
        None,
    ]
}

/// One SQL_ALL_CATALOGS row: the catalog and NULLs in the other four columns.
fn catalog_row() -> [Option<String>; 5] {
    [Some("flex_odbc_test".to_owned()), None, None, None, None]
}

fn assert_columns(stmt: SQLHSTMT) {
    let (return_code, count) = num_result_cols(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 5);

    for (index, name) in COLUMN_NAMES.iter().enumerate() {
        let column = SQLUSMALLINT::try_from(index + 1).expect("column number");
        let (
            return_code,
            actual_name,
            name_length,
            data_type,
            column_size,
            _decimal_digits,
            nullable,
        ) = describe_col(stmt, column, 128, false);
        assert_eq!(return_code, SQL_SUCCESS, "column {column}");
        assert_eq!(actual_name.as_deref(), Some(*name), "column {column} name");
        assert_eq!(
            name_length,
            SQLSMALLINT::try_from(name.len()).expect("name length"),
            "column {column}"
        );
        let expected_type = match index {
            3 => 12,
            4 => 12,
            _ => -9,
        };
        assert_eq!(data_type, expected_type, "column {column} type");
        let expected_size = match index {
            0..=2 => 128,
            3 => 32,
            _ => 254,
        };
        assert_eq!(column_size, expected_size, "column {column} size");
        assert_eq!(nullable, SQL_NULLABLE, "column {column} nullable");
    }
}

#[test]
fn statement_tables() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- All filters null: the whole sample catalog ---
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_columns(stmt);
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- Exact, wildcard, and no-match table filters ---
    assert_eq!(call_table(stmt, FilterArg::nts(b"customers")), SQL_SUCCESS);
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(call_table(stmt, FilterArg::nts(b"c%")), SQL_SUCCESS);
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_table(stmt, FilterArg::nts(b"no_such_table_xyz")),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    // An empty initial page reports a row count of 0.
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // An explicit length selects that prefix of the buffer.
    assert_eq!(
        call_table(stmt, FilterArg::explicit(b"customersXYZ", 9)),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- TableType is a value list; an empty list applies no restriction ---
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"TABLE"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"'VIEW'"),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A null filter is unconstrained; an empty one matches only "" ---
    for (catalog, schema, table) in [
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
        ),
        (
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
            FilterArg::null(),
        ),
        (
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
    ] {
        assert_eq!(
            call_tables(stmt, catalog, schema, table, FilterArg::null()),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "an empty catalog/schema/table filter must not match"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- A catalog filter is a search pattern; "%" matches the sample ---
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"%"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(
        call_table(stmt, FilterArg::explicit(b"customers", -5)),
        SQL_ERROR
    );
    expect_state(stmt, "HY090", "SQLTables with a negative filter length");

    // --- Metadata and get-data read the installed catalog ---
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    let (return_code, count) = col_attribute_numeric(stmt, 2, SQL_DESC_COUNT);
    assert_eq!((return_code, count), (SQL_SUCCESS, 5));
    let (return_code, text, length) = col_attribute_character(stmt, 3, SQL_DESC_NAME, 128, false);
    assert_eq!(
        (return_code, text.as_deref(), length),
        (SQL_SUCCESS, Some("TABLE_NAME"), 10)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 128);
    assert_eq!(
        (return_code, text.as_deref(), indicator),
        (SQL_SUCCESS, Some("flex_odbc_test"), Some(14))
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- An open cursor is 24000 before any state change ---
    let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(select.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER),
        SQL_SUCCESS
    );
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "24000", "SQLTables over an open cursor");
    // The open cursor is untouched.
    assert_eq!(num_result_cols(stmt).1, 2);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A successful catalog call clears the prepared state ---
    let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(
            stmt,
            Some(prepared.as_mut_slice()),
            SQL_NTS_LEN as SQLINTEGER
        ),
        SQL_SUCCESS
    );
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a catalog call");

    // --- Null, stale, and disconnected handles are invalid ---
    assert_eq!(
        tables(
            std::ptr::null_mut(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("tables-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_tables failure");
    let fail_env = alloc_env();
    let fail_dbc = alloc_connect(fail_env);
    connect(fail_dbc);
    let (allocated, failed_stmt) = alloc_handle(SQL_HANDLE_STMT, fail_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(call_all_null(failed_stmt), SQL_ERROR);
    expect_state(failed_stmt, "HYT00", "tables-fail");
    expect_success(
        free_handle(SQL_HANDLE_STMT, failed_stmt),
        "free STMT after tables-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, fail_dbc),
        "free DBC after tables-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, fail_env),
        "free ENV after tables-fail",
    );

    config.clear_mode();
    drop(fail_state);

    // --- A transport failure is 08S01 with the sidecar shut down ---
    config.set_mode("die-after-connect");
    let broken_env = alloc_env();
    let broken_dbc = alloc_connect(broken_env);
    connect(broken_dbc);
    let (allocated, broken_stmt) = alloc_handle(SQL_HANDLE_STMT, broken_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(call_all_null(broken_stmt), SQL_ERROR);
    expect_state(broken_stmt, "08S01", "tables after sidecar exit");
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, broken_stmt),
        "free STMT after 08S01",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, broken_dbc),
        "free DBC after 08S01",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, broken_env),
        "free ENV after 08S01",
    );

    // --- The main statement is stale after its handle is freed; disconnect
    // invalidates the remaining handles ---
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    assert_eq!(call_all_null(stmt), SQL_INVALID_HANDLE);

    let (allocated, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(call_all_null(stale), SQL_INVALID_HANDLE);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A connected environment and statement driving the mock in `mode`.
fn fresh_catalog_statement(mode: &str) -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode(mode);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    (config, env, dbc, stmt)
}

fn free_catalog_statement(_config: SidecarConfig, env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

fn prepare_select(stmt: SQLHSTMT) {
    let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(
            stmt,
            Some(prepared.as_mut_slice()),
            SQL_NTS_LEN as SQLINTEGER
        ),
        SQL_SUCCESS
    );
}

#[test]
fn tables_success_without_result_is_hy000() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("tables-no-result");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLTables with no result");
    // No zero-column cursor opens: the statement is left idle.
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLTables with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_success_with_info_without_result_is_hy000() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("tables-no-result-with-info");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLTables with info and no result");
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_malformed_reply_leaves_statement_idle() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("tables-no-result");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLTables with no result");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLFetch after SQLTables with no result");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLTables with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_malformed_reply_from_prepared_state() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("tables-no-result");
    prepare_select(stmt);
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLTables with no result after prepare");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLExecute after SQLTables with no result");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLFetch after SQLTables with no result");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLTables with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_result_without_page_is_empty_cursor() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("tables-no-page");
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 5));
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_well_formed_reply_unchanged() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 5));
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

/// The Power BI schema level: an empty schema with an empty table name under a
/// concrete catalog enumerates the catalog's schemas, one row each.
#[test]
fn tables_empty_schema_enumerates_schemas() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        read_rows(stmt),
        [[
            Some("flex_odbc_test".to_owned()),
            Some("dbo".to_owned()),
            None,
            None,
            None,
        ]]
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

/// The empty-schema boundary: a null table name keeps the reference literal
/// (tables without a schema), so the sample catalog has no rows.
#[test]
fn tables_empty_schema_null_table_is_empty() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

/// SQL_ALL_CATALOGS keeps precedence over the schema enumeration, and a
/// wildcard catalog is still an ordinary search pattern.
#[test]
fn tables_all_catalogs_unchanged() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"%"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [catalog_row()]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"%"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

#[test]
fn tables_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"\"FLEX_ODBC_TEST\""),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    for table in [&b"%"[..], &b"order_"[..]] {
        assert_eq!(
            call_tables(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::nts(table),
                FilterArg::null(),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "SQL_TRUE must treat {} literally",
            String::from_utf8_lossy(table)
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // SQL_FALSE keeps case-sensitive literals and pattern wildcards.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"order_"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"CUSTOMERS"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for (catalog, schema, table) in [
        (
            FilterArg::null(),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
        ),
        (
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
        ),
        (
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::null(),
        ),
    ] {
        assert_eq!(
            call_tables(stmt, catalog, schema, table, FilterArg::null()),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQL_TRUE null SQLTables identifier");
    }

    // A null TableType remains unconstrained and succeeds.
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Under SQL_FALSE all three names are unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(read_rows(stmt), [expected("customers"), expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_metadata_id_true_table_type_unaffected() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    for (table_type, expected_rows) in [
        (None, 1),
        (Some(&b"TABLE"[..]), 1),
        (Some(&b"'TABLE'"[..]), 1),
        (Some(&b""[..]), 1),
        (Some(&b"'TABLE','VIEW'"[..]), 1),
        (Some(&b"'VIEW'"[..]), 0),
        (Some(&b"%"[..]), 1),
    ] {
        let mut false_rows = Vec::new();
        let mut true_rows = Vec::new();
        for (metadata_id, rows) in [(0, &mut false_rows), (1, &mut true_rows)] {
            assert_eq!(set_metadata_id(stmt, metadata_id), SQL_SUCCESS);
            let table_type = match table_type {
                None => FilterArg::null(),
                Some(bytes) if bytes.is_empty() => FilterArg::explicit(bytes, 0),
                Some(bytes) => FilterArg::nts(bytes),
            };
            assert_eq!(
                call_tables(
                    stmt,
                    FilterArg::nts(b"flex_odbc_test"),
                    FilterArg::nts(b"dbo"),
                    FilterArg::nts(b"orders"),
                    table_type,
                ),
                SQL_SUCCESS
            );
            *rows = read_rows(stmt);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        assert_eq!(true_rows, false_rows);
        assert_eq!(true_rows.len(), expected_rows);
        assert!(true_rows.is_empty() || true_rows == [expected("orders")]);
    }
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_metadata_id_true_all_catalogs_literal() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"%"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"%"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [catalog_row()]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_metadata_id_schema_enumeration_false_only() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::explicit(b"", 0),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        read_rows(stmt),
        [[
            Some("flex_odbc_test".to_owned()),
            Some("dbo".to_owned()),
            None,
            None,
            None,
        ]]
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn tables_metadata_id_scope_inherit_and_override_in_catalog() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_METADATA_ID, 1 as SQLPOINTER, 0,),
        SQL_SUCCESS
    );
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST"),
            FilterArg::nts(b"DBO"),
            FilterArg::nts(b"CUSTOMERS"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("customers")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"order_"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A statement-level override is unaffected by a later connection change.
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_METADATA_ID, 0 as SQLPOINTER, 0,),
        SQL_SUCCESS
    );
    assert_eq!(
        call_tables(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"order_"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt), [expected("orders")]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let (allocated, second) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(set_metadata_id(second, 1), SQL_SUCCESS);
    assert_eq!(
        call_tables(
            second,
            FilterArg::nts(b"FLEX_ODBC_TEST"),
            FilterArg::nts(b"DBO"),
            FilterArg::nts(b"ORDERS"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(second), [expected("orders")]);
    assert_eq!(close_cursor(second), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}
