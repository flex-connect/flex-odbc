// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLSpecialColumns` under `SQL_ATTR_METADATA_ID`.
//!
//! The fixture pins the identifier semantics under `SQL_TRUE`: nondelimited
//! names fold with trailing spaces removed, quoted names are case-sensitive
//! literals, `%`/`_` are literal characters, and a null identifier is `HY009`.
//! `TableName` is required in both modes; the invalid `IdentifierType` `HY097`
//! check precedes the request, and `SQL_FALSE` keeps the existing behavior.

use flex_odbc_test_harness::*;

const MAX_FETCH_ROWS: usize = 2 * 500 + 1;
const SQL_SCOPE_CURROW: SQLSMALLINT = 0;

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
    special_columns(
        stmt,
        SQL_BEST_ROWID,
        catalog,
        schema,
        table,
        SQL_SCOPE_CURROW,
        SQL_NULLABLE,
    )
}

fn set_metadata_id(stmt: SQLHSTMT, value: isize) -> SQLRETURN {
    set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, value as SQLPOINTER, 0)
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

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
                assert!(rows.len() <= MAX_FETCH_ROWS);
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    rows
}

fn fresh_statement() -> (SidecarConfig, SQLHENV, SQLHDBC, SQLHSTMT) {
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

fn free_statement(_config: SidecarConfig, env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn special_columns_metadata_id_true_identifier_semantics() {
    let (config, env, dbc, stmt) = fresh_statement();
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
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1].as_deref(), Some("customer_id"));
    assert_eq!(rows[0][3].as_deref(), Some("INTEGER"));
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
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1].as_deref(), Some("order_id"));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A delimited identifier is case-sensitive; wildcards are literal.
    for (catalog, schema, table) in [
        (
            b"\"FLEX_ODBC_TEST\"" as &[u8],
            b"\"dbo\"" as &[u8],
            b"\"customers\"" as &[u8],
        ),
        (b"flex_odbc_test", b"\"dbo\"", b"\"CUSTOMERS\""),
        (b"flex_odbc_test", b"dbo", b"c%"),
        (b"flex_odbc_test", b"dbo", b"customer_"),
    ] {
        assert_eq!(
            call(
                stmt,
                FilterArg::nts(catalog),
                FilterArg::nts(schema),
                FilterArg::nts(table),
            ),
            SQL_SUCCESS
        );
        assert!(
            read_rows(stmt).is_empty(),
            "SQL_TRUE must treat names literally"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    // SQL_ROWVER remains a valid successful empty result under SQL_TRUE.
    assert_eq!(
        special_columns(
            stmt,
            SQL_ROWVER,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"orders"),
            SQL_SCOPE_CURROW,
            SQL_NULLABLE,
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQL_FALSE keeps literal case-sensitive names.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"customers"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::nts(b"flex_odbc_test"),
            FilterArg::nts(b"dbo"),
            FilterArg::nts(b"CUSTOMERS"),
        ),
        SQL_SUCCESS
    );
    assert!(read_rows(stmt).is_empty());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_statement(config, env, dbc, stmt);
}

#[test]
fn special_columns_metadata_id_true_null_identifiers() {
    let (config, env, dbc, stmt) = fresh_statement();
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    for (catalog, schema) in [
        (FilterArg::null(), FilterArg::nts(b"dbo")),
        (FilterArg::nts(b"flex_odbc_test"), FilterArg::null()),
    ] {
        assert_eq!(
            call(stmt, catalog, schema, FilterArg::nts(b"customers")),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQL_TRUE null SQLSpecialColumns identifier");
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
            ),
            SQL_ERROR
        );
        expect_state(stmt, "HY009", "SQLSpecialColumns with a null TableName");
    }

    // An invalid IdentifierType is HY097 before the request, even with
    // SQL_TRUE and a null identifier.
    assert_eq!(set_metadata_id(stmt, 1), SQL_SUCCESS);
    assert_eq!(
        special_columns(
            stmt,
            99,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            SQL_SCOPE_CURROW,
            SQL_NULLABLE,
        ),
        SQL_ERROR
    );
    expect_state(stmt, "HY097", "SQLSpecialColumns invalid IdentifierType");

    // Under SQL_FALSE the catalog and schema null filters are unconstrained.
    assert_eq!(set_metadata_id(stmt, 0), SQL_SUCCESS);
    assert_eq!(
        call(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
        ),
        SQL_SUCCESS
    );
    assert_eq!(read_rows(stmt).len(), 1);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    free_statement(config, env, dbc, stmt);
}
