//! SDK conformance: the fixed per-call cost of `SQLFetch` is not observable in
//! returns or SQLSTATEs, so this file pins the one behavior a regression would
//! change: a page is requested once per 100-row page, never per `SQLFetch`.
//!
//! The reused scratch buffers and the O(1) per-cell text allocations are
//! host-internal and are proven by `sdk/` unit tests. The registry lock is
//! released before any round trip by construction; no unit test counts
//! registry locks. This tier drives the mock end to end.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// The `fetch-batches` mode answers this execute with one row and a pending
/// remainder, so the second `SQLFetch` crosses the page boundary once.
const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";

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

fn execute(stmt: SQLHSTMT, query: &[u8]) {
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

#[test]
fn fetch_call_cost() {
    let sidecar = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    sidecar.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(
        report_count(&sidecar.reported(), "request fetch"),
        0,
        "the initial page is buffered by the execute reply"
    );

    // The first row comes from the buffered page.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        report_count(&sidecar.reported(), "request fetch"),
        0,
        "a buffered row sends no fetch request"
    );

    // Row 2 crosses the page boundary and asks the sidecar exactly once.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        report_count(&sidecar.reported(), "request fetch"),
        1,
        "the next page is requested once"
    );

    // Rows on the buffered second page do not re-fetch.
    for row in 3..=6 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "second-page row {row}");
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(
        report_count(&sidecar.reported(), "request fetch"),
        1,
        "later buffered rows send no fetch request"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
