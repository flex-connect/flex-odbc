// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLColumns` catalog.
//!
//! The captured `sql_columns_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the sample
//! catalog's eighteen reference columns and rows, the table/column
//! filter/wildcard semantics, paging, and the direct-FFI state and failure
//! paths: the open-cursor `24000`, the cleared prepared state (`HY010`), a
//! negative filter length (`HY090`), invalid handles, a sidecar-reported
//! failure, and a transport failure.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result (502 rows). A sidecar that returns `SQL_SUCCESS` forever
/// instead of `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const COLUMN_NAMES: [&str; 18] = [
    "TABLE_CAT",
    "TABLE_SCHEM",
    "TABLE_NAME",
    "COLUMN_NAME",
    "DATA_TYPE",
    "TYPE_NAME",
    "COLUMN_SIZE",
    "BUFFER_LENGTH",
    "DECIMAL_DIGITS",
    "NUM_PREC_RADIX",
    "NULLABLE",
    "REMARKS",
    "COLUMN_DEF",
    "SQL_DATA_TYPE",
    "SQL_DATETIME_SUB",
    "CHAR_OCTET_LENGTH",
    "ORDINAL_POSITION",
    "IS_NULLABLE",
];

/// The reference column metadata: type code, size, and nullability.
const COLUMN_TYPES: [(i16, usize, bool); 18] = [
    (12, 128, true),
    (12, 128, true),
    (12, 128, false),
    (12, 128, false),
    (5, 5, false),
    (12, 128, false),
    (4, 10, true),
    (4, 10, true),
    (5, 5, true),
    (5, 5, true),
    (5, 5, false),
    (12, 254, true),
    (12, 4000, true),
    (5, 5, false),
    (5, 5, true),
    (4, 10, true),
    (4, 10, false),
    (12, 254, true),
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

fn call_columns(
    stmt: SQLHSTMT,
    catalog: FilterArg,
    schema: FilterArg,
    table: FilterArg,
    column: FilterArg,
) -> SQLRETURN {
    columns(stmt, catalog, schema, table, column)
}

fn call_all_null(stmt: SQLHSTMT) -> SQLRETURN {
    call_columns(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    )
}

fn call_table(stmt: SQLHSTMT, pattern: FilterArg) -> SQLRETURN {
    call_columns(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        pattern,
        FilterArg::null(),
    )
}

fn call_table_column(stmt: SQLHSTMT, table: FilterArg, column: FilterArg) -> SQLRETURN {
    call_columns(stmt, FilterArg::null(), FilterArg::null(), table, column)
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 18] {
    let mut row: [Option<String>; 18] = Default::default();
    for (index, cell) in row.iter_mut().enumerate() {
        let column = SQLUSMALLINT::try_from(index + 1).expect("column number");
        let (return_code, text, indicator) = get_data(stmt, column, SQL_C_CHAR, 128);
        assert_eq!(return_code, SQL_SUCCESS, "column {column}");
        *cell = if indicator == Some(SQL_NULL_DATA) {
            assert_eq!(text, None, "column {column} is NULL");
            None
        } else {
            Some(text.unwrap_or_else(|| panic!("column {column} has text")))
        };
    }
    row
}

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 18]> {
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

fn table_names(rows: &[[Option<String>; 18]]) -> Vec<String> {
    rows.iter()
        .map(|row| row[2].clone().expect("TABLE_NAME is not NULL"))
        .collect()
}

fn column_names(rows: &[[Option<String>; 18]]) -> Vec<String> {
    rows.iter()
        .map(|row| row[3].clone().expect("COLUMN_NAME is not NULL"))
        .collect()
}

fn assert_columns(stmt: SQLHSTMT) {
    let (return_code, count) = num_result_cols(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 18);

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
        let (expected_type, expected_size, is_nullable) = COLUMN_TYPES[index];
        assert_eq!(data_type, expected_type, "column {column} type");
        assert_eq!(column_size, expected_size, "column {column} size");
        assert_eq!(
            nullable,
            if is_nullable {
                SQL_NULLABLE
            } else {
                SQL_NO_NULLS
            },
            "column {column} nullable"
        );
    }
}

#[test]
fn statement_columns() {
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
    let all = read_rows(stmt);
    assert_eq!(
        table_names(&all),
        [
            "customers",
            "customers",
            "customers",
            "customers",
            "customers",
            "customers",
            "customers",
            "orders",
            "orders",
            "orders",
            "orders",
            "orders",
            "orders",
            "orders",
        ]
    );
    assert_eq!(
        column_names(&all),
        [
            "customer_id",
            "name",
            "country",
            "created_at",
            "credit_limit",
            "active",
            "rating",
            "order_id",
            "customer_id",
            "revenue",
            "order_ts",
            "discount_rate",
            "quantity",
            "paid",
        ]
    );
    // The first row is customers.customer_id with its derived metadata.
    assert_eq!(all[0][0], None, "TABLE_CAT is NULL");
    assert_eq!(all[0][1], None, "TABLE_SCHEM is NULL");
    assert_eq!(all[0][4].as_deref(), Some("4"), "DATA_TYPE");
    assert_eq!(all[0][5].as_deref(), Some("integer"), "TYPE_NAME");
    // Every SQLColumns TYPE_NAME matches the host SQLGetTypeInfo catalog, which
    // uses the ANSI spellings (wvarchar, not the SQL Server nvarchar).
    assert_eq!(
        all[1][5].as_deref(),
        Some("wvarchar"),
        "customers.name TYPE_NAME"
    );
    assert_eq!(
        all[2][5].as_deref(),
        Some("varchar"),
        "customers.country TYPE_NAME"
    );
    assert_eq!(
        all[3][5].as_deref(),
        Some("timestamp"),
        "customers.created_at TYPE_NAME"
    );
    assert_eq!(
        all[3][4].as_deref(),
        Some("93"),
        "customers.created_at DATA_TYPE under SQL_OV_ODBC3"
    );
    assert_eq!(
        all[4][5].as_deref(),
        Some("decimal"),
        "customers.credit_limit TYPE_NAME"
    );
    assert_eq!(
        all[5][5].as_deref(),
        Some("bit"),
        "customers.active TYPE_NAME"
    );
    assert_eq!(
        all[6][5].as_deref(),
        Some("double precision"),
        "customers.rating TYPE_NAME"
    );
    assert_eq!(all[0][6].as_deref(), Some("10"), "COLUMN_SIZE");
    assert_eq!(all[0][7].as_deref(), Some("4"), "BUFFER_LENGTH");
    assert_eq!(all[0][8].as_deref(), Some("0"), "DECIMAL_DIGITS");
    assert_eq!(all[0][9].as_deref(), Some("10"), "NUM_PREC_RADIX");
    assert_eq!(all[0][10].as_deref(), Some("0"), "NULLABLE");
    assert_eq!(all[0][11], None, "REMARKS is NULL");
    assert_eq!(all[0][12], None, "COLUMN_DEF is NULL");
    assert_eq!(all[0][13].as_deref(), Some("4"), "SQL_DATA_TYPE");
    assert_eq!(all[0][14], None, "SQL_DATETIME_SUB is NULL");
    assert_eq!(all[0][15], None, "CHAR_OCTET_LENGTH is NULL");
    assert_eq!(all[0][16].as_deref(), Some("1"), "ORDINAL_POSITION");
    assert_eq!(all[0][17].as_deref(), Some("NO"), "IS_NULLABLE");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- Exact, wildcard, and no-match table filters ---
    assert_eq!(call_table(stmt, FilterArg::nts(b"customers")), SQL_SUCCESS);
    assert_eq!(column_names(&read_rows(stmt)).len(), 7);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(call_table(stmt, FilterArg::nts(b"c%")), SQL_SUCCESS);
    assert_eq!(table_names(&read_rows(stmt)), ["customers"; 7]);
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
    assert_eq!(column_names(&read_rows(stmt)).len(), 7);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- The column filter is a pattern; a table + column narrows both ---
    assert_eq!(
        call_table_column(stmt, FilterArg::nts(b"customers"), FilterArg::nts(b"name")),
        SQL_SUCCESS
    );
    assert_eq!(column_names(&read_rows(stmt)), ["name"]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_table_column(stmt, FilterArg::nts(b"customers"), FilterArg::nts(b"%e%")),
        SQL_SUCCESS
    );
    assert_eq!(
        column_names(&read_rows(stmt)),
        [
            "customer_id",
            "name",
            "created_at",
            "credit_limit",
            "active"
        ]
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A null filter is unconstrained; an empty one matches only "" ---
    for (catalog, schema, table, column) in [
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
        ),
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::explicit(b"", 0),
        ),
        (
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        (
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
            FilterArg::null(),
            FilterArg::null(),
        ),
        // The sample has no catalog/schema, so a pattern cannot match them.
        (
            FilterArg::nts(b"%"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
    ] {
        assert_eq!(
            call_columns(stmt, catalog, schema, table, column),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "an empty or pattern catalog/schema/table/column filter must not match"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(
        call_table(stmt, FilterArg::explicit(b"customers", -5)),
        SQL_ERROR
    );
    expect_state(stmt, "HY090", "SQLColumns with a negative filter length");

    // --- Metadata and get-data read the installed catalog ---
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    let (return_code, count) = col_attribute_numeric(stmt, 4, SQL_DESC_COUNT);
    assert_eq!((return_code, count), (SQL_SUCCESS, 18));
    let (return_code, text, length) = col_attribute_character(stmt, 4, SQL_DESC_NAME, 128, false);
    assert_eq!(
        (return_code, text.as_deref(), length),
        (SQL_SUCCESS, Some("COLUMN_NAME"), 11)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 3, SQL_C_CHAR, 128);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, Some(9)));
    assert_eq!(text.as_deref(), Some("customers"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- An open cursor is 24000 before any state change ---
    let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(select.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER),
        SQL_SUCCESS
    );
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "24000", "SQLColumns over an open cursor");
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
        columns(
            std::ptr::null_mut(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("columns-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_columns failure");
    let fail_env = alloc_env();
    let fail_dbc = alloc_connect(fail_env);
    connect(fail_dbc);
    let (allocated, failed_stmt) = alloc_handle(SQL_HANDLE_STMT, fail_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(call_all_null(failed_stmt), SQL_ERROR);
    expect_state(failed_stmt, "HYT00", "columns-fail");
    expect_success(
        free_handle(SQL_HANDLE_STMT, failed_stmt),
        "free STMT after columns-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, fail_dbc),
        "free DBC after columns-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, fail_env),
        "free ENV after columns-fail",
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
    expect_state(broken_stmt, "08S01", "columns after sidecar exit");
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

#[test]
fn statement_columns_fetches_more_than_one_page() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // Set before the environment spawns its sidecar.
    config.set_mode("columns-batches");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    let rows = read_rows(stmt);

    // The first page holds PAGE_SIZE rows; the tail arrives through the host's
    // catalog fetch continuation.
    assert_eq!(rows.len(), 502);
    assert_eq!(rows[0][3].as_deref(), Some("customer_id"));
    assert_eq!(rows[501][3].as_deref(), Some("column_501"));
    assert!(
        config.reported().contains("request fetch"),
        "the catalog continuation must send a fetch request: {}",
        config.reported()
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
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
fn columns_success_without_result_is_hy000() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("columns-no-result");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLColumns with no result");
    // No zero-column cursor opens: the statement is left idle.
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLColumns with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn columns_success_with_info_without_result_is_hy000() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("columns-no-result-with-info");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLColumns with info and no result");
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn columns_malformed_reply_leaves_statement_idle() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("columns-no-result");
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLColumns with no result");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLFetch after SQLColumns with no result");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLColumns with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn columns_malformed_reply_from_prepared_state() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("columns-no-result");
    prepare_select(stmt);
    assert_eq!(call_all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY000", "SQLColumns with no result after prepare");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLExecute after SQLColumns with no result");
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "SQLFetch after SQLColumns with no result");
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_state(
        stmt,
        "HY010",
        "SQLNumResultCols after SQLColumns with no result",
    );
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn columns_result_without_page_is_empty_cursor() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("columns-no-page");
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 18));
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

#[test]
fn columns_well_formed_reply_unchanged() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 18));
    assert_eq!(read_rows(stmt).len(), 14);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}

/// Under `SQL_OV_ODBC2`, catalog DATA_TYPE reports 9/10/11 for wire 91/92/93
/// while SQL_DATA_TYPE/SQL_DATETIME_SUB keep the verbose SQL_DATETIME pair,
/// and approximate-numeric COLUMN_SIZE is the binary precision.
#[test]
fn columns_under_odbc2_map_datetime_codes() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(call_table(stmt, FilterArg::nts(b"customers")), SQL_SUCCESS);
    let rows = read_rows(stmt);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let created_at = rows
        .iter()
        .find(|row| row[3].as_deref() == Some("created_at"))
        .expect("created_at row");
    assert_eq!(created_at[4].as_deref(), Some("11"), "DATA_TYPE");
    assert_eq!(created_at[13].as_deref(), Some("9"), "SQL_DATA_TYPE");
    assert_eq!(created_at[14].as_deref(), Some("3"), "SQL_DATETIME_SUB");

    let rating = rows
        .iter()
        .find(|row| row[3].as_deref() == Some("rating"))
        .expect("rating row");
    assert_eq!(rating[6].as_deref(), Some("53"), "binary precision");

    free_catalog_statement(config, env, dbc, stmt);
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

#[test]
fn columns_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call_columns(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
            FilterArg::nts(b"CUSTOMER_ID  "),
        ),
        SQL_SUCCESS
    );
    assert_eq!(table_names(&read_rows(stmt)), ["customers"]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_columns(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            FilterArg::nts(b"\"customer_id\""),
        ),
        SQL_SUCCESS
    );
    assert_eq!(table_names(&read_rows(stmt)), ["customers"]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for (table, column) in [
        (b"\"CUSTOMERS\"" as &[u8], b"\"customer_id\"" as &[u8]),
        (b"\"customers\"", b"\"CUSTOMER_ID\""),
        (b"\"customers\"", b"%"),
        (b"order_", b"%"),
    ] {
        assert_eq!(
            call_columns(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::nts(table),
                FilterArg::nts(column),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "SQL_TRUE must treat {} and {} as identifiers",
            String::from_utf8_lossy(table),
            String::from_utf8_lossy(column)
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // An empty identifier matches no sample catalog name.
    assert_eq!(
        call_columns(
            stmt,
            FilterArg::explicit(b"", 0),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::nts(b"customer_id"),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQL_FALSE keeps case-sensitive literals and pattern wildcards.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call_columns(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::nts(b"customer_%"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(column_names(&read_rows(stmt)), ["customer_id"]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call_columns(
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
fn columns_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_catalog_statement("ok");
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for (catalog, schema, table, column) in [
        (
            FilterArg::null(),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        (
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        (
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::null(),
            FilterArg::null(),
        ),
        (
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
    ] {
        assert_eq!(
            call_columns(stmt, catalog, schema, table, column),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQL_TRUE null SQLColumns identifier");
    }

    // Under SQL_FALSE all four names are unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(call_all_null(stmt), SQL_SUCCESS);
    assert_eq!(read_rows(stmt).len(), 14);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_catalog_statement(config, env, dbc, stmt);
}
