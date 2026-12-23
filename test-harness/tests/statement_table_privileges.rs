// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLTablePrivileges` catalog.
//!
//! The captured `sql_table_privileges_*` scenarios replay through the golden
//! suite and assert only the return code and SQLSTATE. This file pins the
//! sample catalog's seven reference columns and ten rows, the literal catalog
//! versus the schema/table search patterns, the null-versus-empty filter, and
//! the direct-FFI state and failure paths: the open-cursor `24000`, the
//! cleared prepared state (`HY010`), a negative filter length (`HY090`), the
//! null and freed handles, the disconnected connection, and the sidecar
//! mapping.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const COLUMN_NAMES: [&str; 7] = [
    "TABLE_CAT",
    "TABLE_SCHEM",
    "TABLE_NAME",
    "GRANTOR",
    "GRANTEE",
    "PRIVILEGE",
    "IS_GRANTABLE",
];

/// The mock catalog's reference column metadata: type code, size, nullability.
const COLUMN_TYPES: [(i16, usize, bool); 7] = [
    (-9, 128, true),
    (-9, 128, true),
    (-9, 128, false),
    (-9, 128, true),
    (-9, 128, false),
    (12, 32, false),
    (12, 3, true),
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

fn call(stmt: SQLHSTMT, catalog: FilterArg, schema: FilterArg, table: FilterArg) -> SQLRETURN {
    table_privileges(stmt, catalog, schema, table)
}

fn filter(name: Option<&str>) -> FilterArg {
    name.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()))
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 7] {
    let mut row: [Option<String>; 7] = Default::default();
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

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 7]> {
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
    assert_eq!(count, 7);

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
fn statement_table_privileges() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- Unfiltered: ten sample rows, five privileges for each table ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert_columns(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 10);

    let customers = &rows[0];
    assert_eq!(customers[0], None, "TABLE_CAT is NULL");
    assert_eq!(customers[1].as_deref(), Some("dbo"));
    assert_eq!(customers[2].as_deref(), Some("customers"));
    assert_eq!(customers[3].as_deref(), Some("dbo"));
    assert_eq!(customers[4].as_deref(), Some("dbo"));
    assert_eq!(customers[5].as_deref(), Some("DELETE"));
    assert_eq!(customers[6].as_deref(), Some("YES"));
    assert_eq!(rows[4][5].as_deref(), Some("UPDATE"));
    assert_eq!(rows[5][2].as_deref(), Some("orders"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- Schema and table names are search patterns ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            filter(Some("d%")),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 10);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("customer_")),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2][2].as_deref(), Some("customers"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let cases: [(&str, usize); 2] = [("custom%", 5), ("no_such_table_xyz", 0)];
    for (pattern, expected) in cases {
        assert_eq!(
            call(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                filter(Some(pattern)),
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_rows(stmt).len(), expected, "table pattern {pattern}");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- The catalog is a literal value, not a search pattern ---
    assert_eq!(
        call(
            stmt,
            filter(Some("flex_odbc_test")),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        read_rows(stmt).len(),
        10,
        "the captured catalog selects the sample catalog"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    for catalog in ["fl%", ""] {
        assert_eq!(
            call(
                stmt,
                filter(Some(catalog)),
                FilterArg::null(),
                FilterArg::null(),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "catalog {catalog:?} must not match"
        );
        assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // --- A null table filter is unconstrained; "" matches only the empty
    // name ---
    assert_eq!(
        call(stmt, FilterArg::null(), FilterArg::null(), filter(Some(""))),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::explicit(b"customers", -5),
        ),
        SQL_ERROR
    );
    expect_state(
        stmt,
        "HY090",
        "SQLTablePrivileges with a negative filter length",
    );

    // --- An open cursor is 24000 before any state change ---
    let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(select.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER),
        SQL_SUCCESS
    );
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_ERROR
    );
    expect_state(stmt, "24000", "SQLTablePrivileges over an open cursor");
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
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a catalog call");

    // --- A null handle is SQL_INVALID_HANDLE ---
    assert_eq!(
        call(
            std::ptr::null_mut(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_INVALID_HANDLE
    );

    // --- A freed statement is SQL_INVALID_HANDLE ---
    let (allocated, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    expect_success(free_handle(SQL_HANDLE_STMT, stale), "free stale STMT");
    assert_eq!(
        call(
            stale,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_INVALID_HANDLE
    );

    // --- A disconnected connection invalidates the statement ---
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("table-privileges-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_table_privileges failure");
    let fail_env = alloc_env();
    let fail_dbc = alloc_connect(fail_env);
    connect(fail_dbc);
    let (allocated, failed_stmt) = alloc_handle(SQL_HANDLE_STMT, fail_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(
        call(
            failed_stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_ERROR
    );
    expect_state(failed_stmt, "HYT00", "table-privileges-fail");

    expect_success(free_handle(SQL_HANDLE_STMT, failed_stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, fail_dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, fail_env), "free ENV");
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

fn fresh_table_privileges_statement() -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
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

fn free_table_privileges_statement(
    _config: SidecarConfig,
    env: SQLHENV,
    dbc: SQLHDBC,
    stmt: SQLHSTMT,
) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn table_privileges_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_table_privileges_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0][1].as_deref(), Some("dbo"));
    assert_eq!(rows[0][2].as_deref(), Some("customers"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"orders\""),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0][2].as_deref(), Some("orders"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for (schema, table) in [
        (b"\"DBO\"" as &[u8], b"\"customers\"" as &[u8]),
        (b"\"dbo\"", b"\"CUSTOMERS\""),
        (b"dbo", b"customer_"),
        (b"dbo", b"custom%"),
    ] {
        assert_eq!(
            call(
                stmt,
                FilterArg::nts(b"flex_odbc_test"),
                FilterArg::nts(schema),
                FilterArg::nts(table),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "SQL_TRUE must treat schema and table literally"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // SQL_FALSE keeps search-pattern semantics.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            filter(Some("d%")),
            filter(Some("customer_")),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 5);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_table_privileges_statement(config, env, dbc, stmt);
}

#[test]
fn table_privileges_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_table_privileges_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for missing in 0..3 {
        let mut args = vec![
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
        ];
        args[missing] = FilterArg::null();
        let [catalog, schema, table]: [FilterArg; 3] = args.try_into().expect("three filters");
        assert_eq!(
            call(stmt, catalog, schema, table),
            SQL_ERROR,
            "null identifier {missing}"
        );
        expect_state(stmt, "HY009", "SQL_TRUE null SQLTablePrivileges identifier");
    }

    // Under SQL_FALSE all three names are unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 10);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_table_privileges_statement(config, env, dbc, stmt);
}
