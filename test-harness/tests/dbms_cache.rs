//! SDK conformance: the per-connection `SQL_DBMS_NAME`/`SQL_DBMS_VER` cache.
//!
//! The value cannot change for a connection, so the first successful
//! `get_info` reply is reused and later calls send no request. Disconnect
//! clears the cache; a reconnect fetches again. The value, width, and
//! truncation behavior are unchanged.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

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

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn text_bytes(bytes: &[u8]) -> &[u8] {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    &bytes[..length]
}

#[test]
fn dbms_cache() {
    let sidecar = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_NAME, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 20));
    assert_eq!(text_bytes(&bytes), b"Microsoft SQL Server");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the first name read fetches once"
    );

    // A second read reuses the cache and sends nothing.
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_NAME, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 20));
    assert_eq!(text_bytes(&bytes), b"Microsoft SQL Server");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the cached name sends no request"
    );

    // The version has its own slot and fetches once.
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 10));
    assert_eq!(text_bytes(&bytes), b"16.00.4245");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 2,
        "the first version read fetches once"
    );
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 10));
    assert_eq!(text_bytes(&bytes), b"16.00.4245");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 2,
        "the cached version sends no request"
    );

    // A null pointer still reports the untruncated byte count from the cache.
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_NAME, 256, true);
    assert_eq!((code, length), (SQL_SUCCESS, 20));
    assert!(bytes.is_empty());
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 2
    );

    // After a disconnect the cached value does not answer; the call is 08003.
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "get_info after disconnect");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 2,
        "a disconnected read sends no request"
    );

    // A reconnect starts a fresh cache and fetches again.
    connect(dbc);
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_NAME, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 20));
    assert_eq!(text_bytes(&bytes), b"Microsoft SQL Server");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 3,
        "a reconnect fetches the name again"
    );

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
