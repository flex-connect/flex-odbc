// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLForeignKeys` catalog.
//!
//! The captured `sql_foreign_keys_*` scenarios replay through the golden suite
//! and assert only the return code and SQLSTATE. This file pins the sample
//! catalog's fourteen reference columns and the `orders.customer_id` ->
//! `customers.customer_id` pair, the three modes, the literal filter
//! semantics, and the direct-FFI state and failure paths: the open-cursor
//! `24000`, the cleared prepared state (`HY010`), the both-null `HY009`, a
//! negative filter length (`HY090`), and the null handle.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const COLUMN_NAMES: [&str; 14] = [
    "PKTABLE_CAT",
    "PKTABLE_SCHEM",
    "PKTABLE_NAME",
    "PKCOLUMN_NAME",
    "FKTABLE_CAT",
    "FKTABLE_SCHEM",
    "FKTABLE_NAME",
    "FKCOLUMN_NAME",
    "KEY_SEQ",
    "UPDATE_RULE",
    "DELETE_RULE",
    "FK_NAME",
    "PK_NAME",
    "DEFERRABILITY",
];

/// The reference column metadata: type code, size, and nullability.
const COLUMN_TYPES: [(i16, usize, bool); 14] = [
    (-9, 128, true),
    (-9, 128, true),
    (-9, 128, false),
    (-9, 128, false),
    (-9, 128, true),
    (-9, 128, true),
    (-9, 128, false),
    (-9, 128, false),
    (5, 5, false),
    (5, 5, true),
    (5, 5, true),
    (-9, 128, true),
    (-9, 128, true),
    (5, 5, true),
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
    pk_catalog: FilterArg,
    pk_schema: FilterArg,
    pk_table: FilterArg,
    fk_catalog: FilterArg,
    fk_schema: FilterArg,
    fk_table: FilterArg,
) -> SQLRETURN {
    foreign_keys(
        stmt, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
    )
}

fn all_null(stmt: SQLHSTMT) -> SQLRETURN {
    call(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    )
}

fn pk_mode(stmt: SQLHSTMT, table: FilterArg) -> SQLRETURN {
    call(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        table,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    )
}

fn fk_mode(stmt: SQLHSTMT, table: FilterArg) -> SQLRETURN {
    call(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        table,
    )
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 14] {
    let mut row: [Option<String>; 14] = Default::default();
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

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 14]> {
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
    assert_eq!(count, 14);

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
fn statement_foreign_keys() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- The PK-specified mode: the sample pair ---
    assert_eq!(pk_mode(stmt, FilterArg::nts(b"customers")), SQL_SUCCESS);
    assert_columns(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row[0], None, "PKTABLE_CAT is NULL");
    assert_eq!(row[1], None, "PKTABLE_SCHEM is NULL");
    assert_eq!(row[2].as_deref(), Some("customers"));
    assert_eq!(row[3].as_deref(), Some("customer_id"));
    assert_eq!(row[4], None, "FKTABLE_CAT is NULL");
    assert_eq!(row[5], None, "FKTABLE_SCHEM is NULL");
    assert_eq!(row[6].as_deref(), Some("orders"));
    assert_eq!(row[7].as_deref(), Some("customer_id"));
    assert_eq!(row[8].as_deref(), Some("1"));
    assert_eq!(row[9].as_deref(), Some("1"));
    assert_eq!(row[10].as_deref(), Some("1"));
    assert_eq!(row[11].as_deref(), Some("FK_orders_customers"));
    assert_eq!(row[12].as_deref(), Some("PK_customers"));
    assert_eq!(row[13].as_deref(), Some("7"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- The FK-specified and both-tables modes ---
    assert_eq!(fk_mode(stmt, FilterArg::nts(b"orders")), SQL_SUCCESS);
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"orders"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- All six names are literal values, not search patterns ---
    for (pk_table, fk_catalog, fk_schema, fk_table) in [
        (
            FilterArg::nts(b"c%"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"no_such_table_xyz"),
        ),
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"no_such_schema_xyz"),
            FilterArg::nts(b"orders"),
        ),
        (
            FilterArg::null(),
            FilterArg::nts(b"no_such_catalog_xyz"),
            FilterArg::null(),
            FilterArg::nts(b"orders"),
        ),
        (
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"", 0),
        ),
    ] {
        assert_eq!(
            call(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                pk_table,
                fk_catalog,
                fk_schema,
                fk_table,
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "a literal filter must not match"
        );
        assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- Both table names null is HY009 ---
    assert_eq!(all_null(stmt), SQL_ERROR);
    expect_state(stmt, "HY009", "SQLForeignKeys with both table names null");

    // --- An empty table name is a valid value, distinct from null ---
    assert_eq!(fk_mode(stmt, FilterArg::explicit(b"", 0)), SQL_SUCCESS);
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(fk_mode(stmt, FilterArg::explicit(b"orders", -5)), SQL_ERROR);
    expect_state(
        stmt,
        "HY090",
        "SQLForeignKeys with a negative filter length",
    );

    // --- An open cursor is 24000 before any state change ---
    let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(select.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER),
        SQL_SUCCESS
    );
    assert_eq!(fk_mode(stmt, FilterArg::nts(b"orders")), SQL_ERROR);
    expect_state(stmt, "24000", "SQLForeignKeys over an open cursor");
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
    assert_eq!(fk_mode(stmt, FilterArg::nts(b"orders")), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a catalog call");

    // --- A null handle is SQL_INVALID_HANDLE ---
    assert_eq!(
        foreign_keys(
            std::ptr::null_mut(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"orders"),
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("foreign-keys-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_foreign_keys failure");
    let fail_env = alloc_env();
    let fail_dbc = alloc_connect(fail_env);
    connect(fail_dbc);
    let (allocated, failed_stmt) = alloc_handle(SQL_HANDLE_STMT, fail_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(fk_mode(failed_stmt, FilterArg::nts(b"orders")), SQL_ERROR);
    expect_state(failed_stmt, "HYT00", "foreign-keys-fail");
    expect_success(
        free_handle(SQL_HANDLE_STMT, failed_stmt),
        "free STMT after foreign-keys-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, fail_dbc),
        "free DBC after foreign-keys-fail",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, fail_env),
        "free ENV after foreign-keys-fail",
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

fn fresh_foreign_keys_statement() -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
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

fn free_foreign_keys_statement(_config: SidecarConfig, env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn foreign_keys_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_foreign_keys_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"ORDERS  "),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][2].as_deref(), Some("customers"));
    assert_eq!(rows[0][6].as_deref(), Some("orders"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            FilterArg::nts(b"\"flex_odbc_test\""),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"orders\""),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for (pk_table, fk_table) in [
        (b"\"CUSTOMERS\"" as &[u8], b"\"orders\"" as &[u8]),
        (b"\"customers\"", b"\"ORDERS\""),
        (b"c%", b"orders"),
        (b"customers", b"order_"),
    ] {
        assert_eq!(
            call(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::nts(pk_table),
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(b"dbo"),
                FilterArg::nts(fk_table),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "SQL_TRUE must treat tables literally"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // A single null table name is HY009 under SQL_TRUE.
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::null(),
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"orders"),
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY009", "SQL_TRUE single null SQLForeignKeys table");
    // Under SQL_FALSE a single null table is the mode selector.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"orders"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_foreign_keys_statement(config, env, dbc, stmt);
}

#[test]
fn foreign_keys_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_foreign_keys_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for missing in 0..6 {
        let mut args = vec![
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"orders"),
        ];
        args[missing] = FilterArg::null();
        let [
            pk_catalog,
            pk_schema,
            pk_table,
            fk_catalog,
            fk_schema,
            fk_table,
        ]: [FilterArg; 6] = args.try_into().expect("six filters");
        assert_eq!(
            call(
                stmt, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
            ),
            SQL_ERROR,
            "null identifier {missing}"
        );
        expect_state(stmt, "HY009", "SQL_TRUE null SQLForeignKeys identifier");
    }
    free_foreign_keys_statement(config, env, dbc, stmt);
}
