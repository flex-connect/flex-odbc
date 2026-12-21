// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLColumns` `TYPE_NAME` parity with `SQLGetTypeInfo`.
//!
//! `SQLColumns` is sidecar-backed, so its `TYPE_NAME` is data-source-dependent.
//! With the mock's default `supports_type_info` advertisement, `SQLGetTypeInfo`
//! is sidecar-backed too and publishes the mock's version-family table; with
//! the capability withheld it is the host-local eighteen-row table. An
//! application (Power BI in particular) matches the two result sets by exact
//! `TYPE_NAME`, so every `SQLColumns` `TYPE_NAME` must resolve to a
//! `SQLGetTypeInfo` row whose `SEARCHABLE` is 2 (`SQL_PRED_BASIC`) or 3
//! (`SQL_SEARCHABLE`).

use std::collections::BTreeSet;

use flex_odbc_test_harness::*;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

/// `SQL_ALL_TYPES`.
const SQL_ALL_TYPES: SQLSMALLINT = 0;

/// `TYPE_NAME` is column 6 of the 18-column `SQLColumns` result set.
const COLUMNS_TYPE_NAME: SQLUSMALLINT = 6;
/// `TYPE_NAME` is column 1 of the 19-column `SQLGetTypeInfo` result set.
const TYPE_INFO_TYPE_NAME: SQLUSMALLINT = 1;
/// `SEARCHABLE` is column 9 of the `SQLGetTypeInfo` result set.
const TYPE_INFO_SEARCHABLE: SQLUSMALLINT = 9;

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

/// Read one column of the current row as character data. `None` is NULL data.
fn read_text(stmt: SQLHSTMT, column: SQLUSMALLINT) -> Option<String> {
    let (return_code, text, indicator) = get_data(stmt, column, SQL_C_CHAR, 128);
    assert_eq!(return_code, SQL_SUCCESS, "column {column}");
    if indicator == Some(SQL_NULL_DATA) {
        assert_eq!(text, None, "column {column} is NULL");
        None
    } else {
        Some(text.unwrap_or_else(|| panic!("column {column} has text")))
    }
}

/// Fetch every row of the current result and map it through `read`.
fn read_rows<T>(stmt: SQLHSTMT, mut read: impl FnMut(SQLHSTMT) -> T) -> Vec<T> {
    let mut rows = Vec::new();
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                rows.push(read(stmt));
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

/// Every `SQLColumns` `TYPE_NAME` resolves to a `SQLGetTypeInfo` row whose
/// `SEARCHABLE` is 2 or 3, and the three names the sidecar previously
/// misspelled are the driver's spellings. This is the sidecar-backed default
/// (mock advertises `supports_type_info`).
#[test]
fn columns_type_names_resolve_to_get_type_info() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    assert_columns_type_names_parity(15);
}

/// With the type-info capability withheld, the host-local eighteen-row table
/// still resolves every `SQLColumns` `TYPE_NAME`.
#[test]
fn columns_type_names_resolve_to_get_type_info_fallback() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    assert_columns_type_names_parity(18);
}

fn assert_columns_type_names_parity(expected_type_info_rows: usize) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Every sample column's TYPE_NAME, read through the mock catalog.
    assert_eq!(
        columns(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    let column_type_names: Vec<String> = read_rows(stmt, |stmt| {
        read_text(stmt, COLUMNS_TYPE_NAME)
            .unwrap_or_else(|| panic!("SQLColumns TYPE_NAME is not NULL"))
    });
    assert_eq!(column_type_names.len(), 14);
    // Close the SQLColumns cursor before opening the catalog on the same
    // statement; SQLGetTypeInfo rejects an open cursor with 24000.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // The catalog's TYPE_NAME and SEARCHABLE, keyed by name.
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    let type_info: Vec<(String, String)> = read_rows(stmt, |stmt| {
        let name =
            read_text(stmt, TYPE_INFO_TYPE_NAME).unwrap_or_else(|| panic!("TYPE_NAME is not NULL"));
        let searchable = read_text(stmt, TYPE_INFO_SEARCHABLE)
            .unwrap_or_else(|| panic!("SEARCHABLE is not NULL"));
        (name, searchable)
    });
    assert_eq!(type_info.len(), expected_type_info_rows);

    // (a) every SQLColumns TYPE_NAME resolves to a SQLGetTypeInfo row, and
    // (b) that row's SEARCHABLE is 2 or 3.
    for name in &column_type_names {
        let (_, searchable) = type_info
            .iter()
            .find(|(type_name, _)| type_name == name)
            .unwrap_or_else(|| panic!("SQLColumns TYPE_NAME {name:?} has no SQLGetTypeInfo row"));
        assert!(
            searchable == "2" || searchable == "3",
            "SQLGetTypeInfo SEARCHABLE for {name:?} is {searchable}, expected 2 or 3"
        );
    }

    // The sample's SQLColumns names are a subset of the catalog: every name it
    // publishes resolves to a row, including the three it previously
    // misspelled.
    let column_names: BTreeSet<&str> = column_type_names.iter().map(String::as_str).collect();
    let host_names: BTreeSet<&str> = type_info.iter().map(|(name, _)| name.as_str()).collect();
    assert!(
        column_names.is_subset(&host_names),
        "SQLColumns TYPE_NAME set is a subset of the SQLGetTypeInfo catalog"
    );
    // (c) the names the catalog publishes in ANSI form.
    for expected in ["integer", "wvarchar", "double precision"] {
        assert!(
            column_names.contains(expected),
            "SQLColumns TYPE_NAME {expected:?} is present"
        );
    }
}
