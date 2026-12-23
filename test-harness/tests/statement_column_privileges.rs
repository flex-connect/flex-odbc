// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the sidecar-backed `SQLColumnPrivileges` catalog.
//!
//! The captured `sql_column_privileges_*` scenarios replay through the golden
//! suite and assert only the return code and SQLSTATE. This file pins the
//! sample catalog's eight reference columns and 56 rows, the literal
//! catalog/schema/table names versus the column search pattern, the required
//! table name, the null-versus-empty column filter, and the direct-FFI state
//! and failure paths: the open-cursor `24000`, the cleared prepared state
//! (`HY010`), a negative filter length (`HY090`), the null and freed handles,
//! the disconnected connection, and the sidecar mapping.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

const COLUMN_NAMES: [&str; 8] = [
    "TABLE_CAT",
    "TABLE_SCHEM",
    "TABLE_NAME",
    "COLUMN_NAME",
    "GRANTOR",
    "GRANTEE",
    "PRIVILEGE",
    "IS_GRANTABLE",
];

/// The mock catalog's reference column metadata: type code, size, nullability.
const COLUMN_TYPES: [(i16, usize, bool); 8] = [
    (-9, 128, true),
    (-9, 128, true),
    (-9, 128, false),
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

fn call(
    stmt: SQLHSTMT,
    catalog: FilterArg,
    schema: FilterArg,
    table: FilterArg,
    column: FilterArg,
) -> SQLRETURN {
    column_privileges(stmt, catalog, schema, table, column)
}

fn filter(name: Option<&str>) -> FilterArg {
    name.map_or_else(FilterArg::null, |name| FilterArg::nts(name.as_bytes()))
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

/// Read one catalog row as character data. `None` is NULL data.
fn read_row(stmt: SQLHSTMT) -> [Option<String>; 8] {
    let mut row: [Option<String>; 8] = Default::default();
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

fn read_rows(stmt: SQLHSTMT) -> Vec<[Option<String>; 8]> {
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
    assert_eq!(count, 8);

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
fn statement_column_privileges() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- The required table selects its seven columns and four privileges ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("customers")),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_columns(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 28);

    let first = &rows[0];
    assert_eq!(first[0], None, "TABLE_CAT is NULL");
    assert_eq!(first[1].as_deref(), Some("dbo"));
    assert_eq!(first[2].as_deref(), Some("customers"));
    assert_eq!(first[3].as_deref(), Some("active"));
    assert_eq!(first[4].as_deref(), Some("dbo"));
    assert_eq!(first[5].as_deref(), Some("dbo"));
    assert_eq!(first[6].as_deref(), Some("INSERT"));
    assert_eq!(first[7].as_deref(), Some("YES"));
    assert_eq!(rows[27][3].as_deref(), Some("rating"));
    assert_eq!(rows[27][6].as_deref(), Some("UPDATE"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- The catalog, schema, and table names are literal values ---
    assert_eq!(
        call(
            stmt,
            filter(Some("flex_odbc_test")),
            FilterArg::null(),
            filter(Some("customers")),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        read_rows(stmt).len(),
        28,
        "the captured catalog selects the sample catalog"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    for catalog in ["fl%", ""] {
        assert_eq!(
            call(
                stmt,
                filter(Some(catalog)),
                FilterArg::null(),
                filter(Some("customers")),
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
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            filter(Some("d%")),
            filter(Some("customers")),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            filter(Some("dbo")),
            filter(Some("customers")),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 28);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("custom%")),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("no_such_table_xyz")),
            FilterArg::null()
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- The column name is a search pattern ---
    let cases: [(&str, usize); 4] = [("name", 4), ("cust%", 4), ("ratin_", 4), ("none%", 0)];
    for (pattern, expected) in cases {
        assert_eq!(
            call(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                filter(Some("customers")),
                filter(Some(pattern)),
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_rows(stmt).len(), expected, "column pattern {pattern}");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
    // `cust%` also matches `customer_id` in the `orders` table.
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("orders")),
            filter(Some("cust%")),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 4);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A null column filter is unconstrained; "" matches only the empty
    // name ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("customers")),
            filter(Some("")),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- A null TableName is HY009 ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY009", "SQLColumnPrivileges with a null TableName");

    // --- A negative length other than SQL_NTS is HY090 ---
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            filter(Some("customers")),
            FilterArg::explicit(b"name", -5),
        ),
        SQL_ERROR
    );
    expect_state(
        stmt,
        "HY090",
        "SQLColumnPrivileges with a negative filter length",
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
            filter(Some("customers")),
            FilterArg::null(),
        ),
        SQL_ERROR
    );
    expect_state(stmt, "24000", "SQLColumnPrivileges over an open cursor");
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
            filter(Some("customers")),
            FilterArg::null(),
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
            filter(Some("customers")),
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
            filter(Some("customers")),
            FilterArg::null(),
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
            filter(Some("customers")),
            FilterArg::null(),
        ),
        SQL_INVALID_HANDLE
    );

    // --- A sidecar-reported failure is mapped from the operation reply ---
    config.set_mode("column-privileges-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock get_column_privileges failure");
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
            filter(Some("customers")),
            FilterArg::null(),
        ),
        SQL_ERROR
    );
    expect_state(failed_stmt, "HYT00", "column-privileges-fail");

    expect_success(free_handle(SQL_HANDLE_STMT, failed_stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, fail_dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, fail_env), "free ENV");
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

fn fresh_column_privileges_statement() -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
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

fn free_column_privileges_statement(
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
fn column_privileges_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_column_privileges_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"FLEX_ODBC_TEST  "),
            FilterArg::nts(b"DBO  "),
            FilterArg::nts(b"CUSTOMERS  "),
            FilterArg::nts(b"CUSTOMER_ID  "),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0][1].as_deref(), Some("dbo"));
    assert_eq!(rows[0][2].as_deref(), Some("customers"));
    assert_eq!(rows[0][3].as_deref(), Some("customer_id"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"  \"flex_odbc_test\"  "),
            FilterArg::nts(b"\"dbo\""),
            FilterArg::nts(b"\"customers\""),
            FilterArg::nts(b"\"active\""),
        ),
        SQL_SUCCESS
    );
    let rows = read_rows(stmt);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0][3].as_deref(), Some("active"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for (table, column) in [
        (b"\"CUSTOMERS\"" as &[u8], b"\"customer_id\"" as &[u8]),
        (b"\"customers\"", b"\"ACTIVE\""),
        (b"customers", b"%"),
        (b"customers", b"customer_%"),
    ] {
        assert_eq!(
            call(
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
            "SQL_TRUE must treat table and column literally"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // SQL_FALSE keeps the table literal and the column search pattern.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            filter(Some("customer_%")),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 4);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_column_privileges_statement(config, env, dbc, stmt);
}

#[test]
fn column_privileges_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_column_privileges_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for missing in 0..4 {
        let mut args = vec![
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
            FilterArg::nts(b"customer_id"),
        ];
        args[missing] = FilterArg::null();
        let [catalog, schema, table, column]: [FilterArg; 4] =
            args.try_into().expect("four filters");
        assert_eq!(
            call(stmt, catalog, schema, table, column),
            SQL_ERROR,
            "null identifier {missing}"
        );
        expect_state(
            stmt,
            "HY009",
            "SQL_TRUE null SQLColumnPrivileges identifier",
        );
    }

    // TableName is required in both modes.
    for metadata_id in [1, 0] {
        assert_eq!(set_metadata_id(stmt, metadata_id), SQL_SUCCESS);
        assert_eq!(
            call(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQLColumnPrivileges with a null TableName");
    }

    // Under SQL_FALSE a null catalog/schema/column is unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 28);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_column_privileges_statement(config, env, dbc, stmt);
}
