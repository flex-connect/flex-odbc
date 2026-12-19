//! SDK conformance: hex and decimal text bytes through the FFI.
//!
//! The O(1) allocation proof is the `sdk/` unit test with a counting
//! allocator. This tier pins the exact output bytes the optimized renderers
//! must still produce: binary -> `SQL_C_CHAR` hex (0x00 and 0xFF), a
//! fixed-scale decimal, and the maximum-width decimal.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const BINARY_QUERY: &[u8] = b"select cast(0x0001ff as varbinary(3)) as bin_value\0";
const DECIMAL_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";
const WIDE_DECIMAL_QUERY: &[u8] = b"select wide_decimal from wide_decimals\0";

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

fn text_bytes(bytes: &[u8]) -> &[u8] {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    &bytes[..length]
}

#[test]
fn render_alloc() {
    let _sidecar = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    // Binary -> character is uppercase hex, two characters per byte. The value
    // carries both a zero byte and 0xFF.
    positioned(stmt, BINARY_QUERY);
    let (code, indicator, buffer) = get_data_bytes(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 6));
    assert_eq!(text_bytes(&buffer), b"0001FF");

    // A fixed-scale decimal keeps its declared scale.
    positioned(stmt, DECIMAL_QUERY);
    let (code, indicator, buffer) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 7));
    assert_eq!(text_bytes(&buffer), b"5000.00");

    // The maximum-width decimal (38 digits, scale 0) is exact.
    positioned(stmt, WIDE_DECIMAL_QUERY);
    let (code, indicator, buffer) = get_data_bytes(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!((code, indicator), (SQL_SUCCESS, 38));
    assert_eq!(
        text_bytes(&buffer),
        b"99999999999999999999999999999999999999"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
