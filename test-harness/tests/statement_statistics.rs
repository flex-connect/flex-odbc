// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLStatistics` catalog.
//!
//! The captured `sql_statistics_*` scenarios replay through the golden suite
//! and assert only the return code and SQLSTATE. This file pins the sample
//! catalog's thirteen reference columns, the table statistic and primary-key
//! index rows, both `Unique` values, the literal filter semantics, and the
//! direct-FFI state and failure paths: the open-cursor `24000`, the cleared
//! prepared state (`HY010`), the required-`TableName` `HY009`, a negative
//! filter length (`HY090`), the null handle, and the sidecar mapping.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const SQL_INDEX_UNIQUE: u16 = 0;
const SQL_INDEX_ALL: u16 = 1;
const SQL_QUICK: u16 = 0;

const COLUMN_NAMES: [&str; 13] = [
    "TABLE_CAT",
    "TABLE_SCHEM",
    "TABLE_NAME",
    "NON_UNIQUE",
    "INDEX_QUALIFIER",
    "INDEX_NAME",
    "TYPE",
    "ORDINAL_POSITION",
    "COLUMN_NAME",
    "ASC_OR_DESC",
    "CARDINALITY",
    "PAGES",
    "FILTER_CONDITION",
];

/// The reference column metadata: type code, size, and nullability.
const COLUMN_TYPES: [(i16, usize, bool); 13] = [
    (-9, 128, true),
    (-9, 128, true),
    (-9, 128, false),
    (5, 5, true),
    (-9, 128, true),
    (-9, 128, true),
    (5, 5, false),
    (5, 5, true),
    (-9, 128, true),
    (1, 1, true),
    (4, 10, true),
    (4, 10, true),
    (12, 128, true),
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

fn call(
    stmt: SQLHSTMT,
    catalog: FilterArg,
    schema: FilterArg,
    table: FilterArg,
    unique: u16,
) -> SQLRETURN {
    statistics(stmt, catalog, schema, table, unique, SQL_QUICK)
}

fn table(stmt: SQLHSTMT, name: &[u8]) -> SQLRETURN {
    call(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::nts(name),
        SQL_INDEX_ALL,
    )
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 13] {
    let mut row: [Option<String>; 13] = Default::default();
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

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 13]> {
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

fn assert_columns(stmt: SQLHSTMT) {
    let (return_code, count) = num_result_cols(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 13);

    for (index, name) in COLUMN_NAMES.iter().enumerate() {
        let column = SQLUSMALLINT::try_from(index + 1).expect("column number");
        let (return_code, actual_name, name_length, data_type, column_size, _, nullable) =
            describe_col(stmt, column, 128, false);
        assert_eq!(return_code, SQL_SUCCESS, "column {column}");
        assert_eq!(actual_name.as_deref(), Some(*name), "column {column} name");
        assert_eq!(
            name_length,
            SQLSMALLINT::try_from(name.len()).expect("name length"),
            "column {column}"
        );
        let (expected_type, expected_size, expected_nullable) = COLUMN_TYPES[index];
        assert_eq!(data_type, expected_type, "column {column} type");
        assert_eq!(column_size, expected_size, "column {column} size");
        assert_eq!(
            nullable,
            if expected_nullable {
                SQL_NULLABLE
            } else {
                SQL_NO_NULLS
            },
            "column {column} nullable"
        );
    }
}

#[test]
fn statement_statistics() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- `customers`: the table statistic and the primary-key index ---
    assert_eq!(table(stmt, b"customers"), SQL_SUCCESS);
    assert_columns(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 2);

    let table_stat = &rows[0];
    assert_eq!(table_stat[0], None, "TABLE_CAT is NULL");
    assert_eq!(table_stat[1], None, "TABLE_SCHEM is NULL");
    assert_eq!(table_stat[2].as_deref(), Some("customers"));
    assert_eq!(
        table_stat[3], None,
        "NON_UNIQUE is NULL for a table statistic"
    );
    assert_eq!(table_stat[4], None);
    assert_eq!(table_stat[5], None);
    assert_eq!(
        table_stat[6].as_deref(),
        Some("0"),
        "TYPE is SQL_TABLE_STAT"
    );
    assert_eq!(table_stat[7], None);
    assert_eq!(table_stat[8], None);
    assert_eq!(table_stat[9], None);
    assert_eq!(table_stat[10].as_deref(), Some("6"), "CARDINALITY");
    assert_eq!(table_stat[11].as_deref(), Some("1"), "PAGES");
    assert_eq!(table_stat[12], None);

    let index = &rows[1];
    assert_eq!(index[2].as_deref(), Some("customers"));
    assert_eq!(index[3].as_deref(), Some("0"), "the index is unique");
    assert_eq!(index[5].as_deref(), Some("PK_customers"));
    assert_eq!(index[6].as_deref(), Some("1"), "TYPE is an index");
    assert_eq!(index[7].as_deref(), Some("1"));
    assert_eq!(index[8].as_deref(), Some("customer_id"));
    assert_eq!(index[9].as_deref(), Some("A"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- `SQL_INDEX_UNIQUE` keeps the table statistic and the unique index ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            SQL_INDEX_UNIQUE,
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 2);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- `orders` and its key ---
    assert_eq!(table(stmt, b"orders"), SQL_SUCCESS);
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][10].as_deref(), Some("7"));
    assert_eq!(rows[1][5].as_deref(), Some("PK_orders"));
    assert_eq!(rows[1][8].as_deref(), Some("order_id"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- All three names are literal values, not search patterns ---
    let literals: [(Option<&str>, Option<&str>, FilterArg); 4] = [
        (None, None, FilterArg::nts(b"c%")),
        (None, None, FilterArg::nts(b"order_")),
        (None, None, FilterArg::nts(b"no_such_table_xyz")),
        (None, None, FilterArg::explicit(b"", 0)),
    ];
    for (catalog, schema, table_name) in literals {
        let catalog = catalog.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        let schema = schema.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        assert_eq!(
            call(stmt, catalog, schema, table_name, SQL_INDEX_ALL),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "a literal filter must not match"
        );
        assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- The captured catalog and schema names select the sample catalog ---
    let captured: [(Option<&str>, Option<&str>); 2] =
        [(Some("flex_odbc_test"), None), (None, Some("dbo"))];
    for (catalog, schema) in captured {
        let catalog = catalog.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        let schema = schema.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        assert_eq!(
            call(
                stmt,
                catalog,
                schema,
                FilterArg::nts(b"customers"),
                SQL_INDEX_ALL,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_rows(stmt).len(),
            2,
            "the captured catalog or schema selects the sample catalog"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
    let unknown: [(Option<&str>, Option<&str>); 2] = [
        (Some("no_such_catalog_xyz"), None),
        (None, Some("no_such_schema_xyz")),
    ];
    for (catalog, schema) in unknown {
        let catalog = catalog.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        let schema = schema.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()));
        assert_eq!(
            call(
                stmt,
                catalog,
                schema,
                FilterArg::nts(b"customers"),
                SQL_INDEX_ALL,
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "an unknown catalog or schema must not match"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- A null TableName is HY009 ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            SQL_INDEX_ALL,
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY009", "SQLStatistics with a null TableName");

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"customers", -5),
            SQL_INDEX_ALL,
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY090", "SQLStatistics with a negative filter length");

    // --- An open cursor is 24000 before any state change ---
    let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(select.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER),
        SQL_SUCCESS
    );
    assert_eq!(table(stmt, b"customers"), SQL_ERROR);
    expect_state(stmt, "24000", "SQLStatistics over an open cursor");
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
    assert_eq!(table(stmt, b"customers"), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a catalog call");

    // --- A null handle is SQL_INVALID_HANDLE ---
    assert_eq!(
        statistics(
            std::ptr::null_mut(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            SQL_INDEX_ALL,
            SQL_QUICK,
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("statistics-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_statistics failure");
    let fail_env = alloc_env();
    let fail_dbc = alloc_connect(fail_env);
    connect(fail_dbc);
    let (allocated, failed_stmt) = alloc_handle(SQL_HANDLE_STMT, fail_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(table(failed_stmt, b"customers"), SQL_ERROR);
    expect_state(failed_stmt, "HYT00", "statistics-fail");
    expect_success(
        free_handle(SQL_HANDLE_STMT, failed_stmt),
        "free STMT after statistics-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, fail_dbc),
        "free DBC after statistics-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, fail_env),
        "free ENV after statistics-fail",
    );

    config.clear_mode();
    drop(fail_state);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

fn fresh_statistics_statement() -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    (config, env, dbc, stmt)
}

fn free_statistics_statement(_config: SidecarConfig, env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn statistics_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_statistics_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
            SQL_INDEX_ALL,
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][2].as_deref(), Some("customers"));
    assert_eq!(rows[1][5].as_deref(), Some("PK_customers"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            SQL_INDEX_ALL,
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 2);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for table in [&b"\"CUSTOMERS\""[..], &b"c%"[..], &b"order_"[..]] {
        assert_eq!(
            call(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::nts(table),
                SQL_INDEX_ALL,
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

    // SQL_FALSE keeps case-sensitive literals and pattern semantics.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            SQL_INDEX_ALL,
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 2);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"CUSTOMERS"),
            SQL_INDEX_ALL,
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_statistics_statement(config, env, dbc, stmt);
}

#[test]
fn statistics_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_statistics_statement();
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
    ] {
        assert_eq!(call(stmt, catalog, schema, table, SQL_INDEX_ALL), SQL_ERROR);
        expect_state(stmt, "HY009", "SQL_TRUE null SQLStatistics identifier");
    }

    // TableName is required in both modes.
    for metadata_id in [1, 0] {
        assert_eq!(set_metadata_id(stmt, metadata_id), SQL_SUCCESS);
        assert_eq!(
            call(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::null(),
                SQL_INDEX_ALL,
            ),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQLStatistics with a null TableName");
    }

    // Under SQL_FALSE a null catalog/schema is unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            SQL_INDEX_ALL,
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 2);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_statistics_statement(config, env, dbc, stmt);
}
