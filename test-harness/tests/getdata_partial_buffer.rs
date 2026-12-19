//! SDK conformance: a `SQLGetData` continuation at a changed `BufferLength`.
//!
//! A character source continues from the cached whole-value encoding; the
//! length-sensitive whole-part categories (numeric here) re-validate the whole
//! part. Returns, indicators, the `01004` warning, and the consumed-column rule
//! are unchanged. The cache-versus-redecode distinction is proven by the
//! `sdk/` unit test that mutates the buffered cell; this tier pins the wire
//! behavior.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const DECIMAL_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";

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

fn positioned(stmt: SQLHSTMT, query: &[u8]) {
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
}

#[test]
fn getdata_partial_buffer() {
    let _sidecar = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    // --- A character source continues from the cache at a changed length ---
    positioned(stmt, NAME_QUERY);
    let (code, indicator, first) = get_data_bytes(stmt, 1, SQL_C_CHAR, 3);
    assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 5));
    assert_eq!(&first[..2], b"Al");
    assert_eq!(first[2], 0);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "the first character part");

    let (code, indicator, second) = get_data_bytes(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    assert_eq!(&second[..3], b"ice");
    assert_eq!(second[3], 0);

    let mut whole = first[..2].to_vec();
    whole.extend_from_slice(&second[..3]);
    assert_eq!(whole, b"Alice", "the parts reassemble the value");

    let (code, _, _) = get_data_bytes(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(code, SQL_NO_DATA, "a consumed column answers SQL_NO_DATA");

    // --- A numeric source re-validates the whole part on a length change ---
    positioned(stmt, DECIMAL_QUERY);
    let (code, _, _) = get_data_bytes(stmt, 1, SQL_C_CHAR, 4);
    assert_eq!(
        code, SQL_ERROR,
        "a buffer below the whole digits is rejected"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22003",
        "the whole part does not fit",
    );

    let (code, indicator, value) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 7));
    assert_eq!(&value[..7], b"5000.00");

    let (code, _, _) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(code, SQL_NO_DATA);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
