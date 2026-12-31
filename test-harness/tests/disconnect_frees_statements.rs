//! SDK conformance: the sidecar "disconnect frees all statements" contract.
//!
//! The host drops statements locally on `SQLDisconnect` and sends no
//! per-statement `free_stmt`; a successful `disconnect` (and `free_connect`)
//! must release every statement under the connection. The mock's test-only
//! statement counter reports `statements <connection_id> opened=<N> open=<M>`
//! on each successful `disconnect`/`free_connect`.
//!
//! See `docs/test-specs/phase-0/refactor-g3-4-disconnect-frees-statements.md`.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
}

/// Allocate `count` statement handles and prepare each, so the sidecar sees
/// `count` distinct statement ids on the connection.
fn prepared_statements(dbc: SQLHDBC, count: usize) -> Vec<SQLHSTMT> {
    let mut statements = Vec::with_capacity(count);
    for _ in 0..count {
        let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        expect_success(allocated, "alloc STMT");
        let mut query = b"select 1\0".to_vec();
        expect_success(
            prepare(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
            "prepare STMT",
        );
        statements.push(stmt);
    }
    statements
}

/// `(connection_id, statement_id)` from every `prepare <conn> <stmt> <query>`
/// report line.
fn prepare_records(report: &str) -> Vec<(u64, u64)> {
    report
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "prepare" {
                return None;
            }
            let connection_id = fields.next()?.parse().ok()?;
            let statement_id = fields.next()?.parse().ok()?;
            Some((connection_id, statement_id))
        })
        .collect()
}

/// `(connection_id, opened, open)` from every
/// `statements <conn> opened=<N> open=<M>` report line.
fn statement_records(report: &str) -> Vec<(u64, usize, usize)> {
    report
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "statements" {
                return None;
            }
            let connection_id = fields.next()?.parse().ok()?;
            let opened = fields.next()?.strip_prefix("opened=")?.parse().ok()?;
            let open = fields.next()?.strip_prefix("open=")?.parse().ok()?;
            if fields.next().is_some() {
                return None;
            }
            Some((connection_id, opened, open))
        })
        .collect()
}

/// Assert the report shows three prepares on one connection with three
/// distinct statement ids, and return that connection id.
fn assert_three_distinct_on_one_connection(report: &str) -> u64 {
    let records = prepare_records(report);
    assert_eq!(
        records.len(),
        3,
        "three prepares reached the sidecar: {report:?}"
    );
    let connection_id = records[0].0;
    assert!(
        records.iter().all(|(conn, _)| *conn == connection_id),
        "all three prepares belong to one connection: {report:?}"
    );
    let mut statement_ids: Vec<u64> = records.iter().map(|(_, stmt)| *stmt).collect();
    statement_ids.sort_unstable();
    statement_ids.dedup();
    assert_eq!(
        statement_ids.len(),
        3,
        "three distinct statement ids reached the sidecar: {report:?}"
    );
    connection_id
}

#[test]
fn disconnect_frees_all_statements_on_the_sidecar() {
    let config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let statements = prepared_statements(dbc, 3);
    let report = config.reported();
    let connection_id = assert_three_distinct_on_one_connection(&report);
    assert!(
        statement_records(&report).is_empty(),
        "no statements line before a disconnect: {report:?}"
    );

    expect_success(disconnect(dbc), "SQLDisconnect");

    let report = config.reported();
    let lines: Vec<&str> = report.lines().collect();
    let disconnect_at = lines
        .iter()
        .position(|line| *line == "request disconnect")
        .unwrap_or_else(|| panic!("no disconnect request: {report:?}"));
    assert!(
        lines[..disconnect_at]
            .iter()
            .all(|line| *line != "request free_stmt"),
        "the host sends no per-statement free_stmt before disconnect: {report:?}"
    );
    assert_eq!(
        statement_records(&report),
        vec![(connection_id, 3, 0)],
        "the sidecar releases all three statements on disconnect: {report:?}"
    );

    // SQLDisconnect invalidates the statement handles locally.
    for statement in &statements {
        assert_eq!(
            free_handle(SQL_HANDLE_STMT, *statement),
            SQL_INVALID_HANDLE,
            "a statement invalidated by disconnect is SQL_INVALID_HANDLE"
        );
    }

    // The connection and session stay open for a later connect on the same DBC.
    connect(dbc);
    let (allocated, statement) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(allocated, "alloc STMT after reconnect");
    let mut query = b"select 1\0".to_vec();
    assert_eq!(
        exec_direct(statement, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS,
        "a reconnect on the same DBC executes a query: {}",
        diagnostics(SQL_HANDLE_STMT, statement)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, statement), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn free_connect_reports_the_same_statement_counts() {
    let config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let statements = prepared_statements(dbc, 3);
    let report = config.reported();
    let connection_id = assert_three_distinct_on_one_connection(&report);

    // The host rejects SQLFreeHandle(DBC) while statement handles are live
    // (HY010), so free the statement handles first; the sidecar's opened count
    // still spans the connection since connect.
    for statement in statements {
        expect_success(free_handle(SQL_HANDLE_STMT, statement), "free STMT");
    }
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free a connected DBC with no live handles",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_DBC, dbc),
        SQL_INVALID_HANDLE,
        "the freed DBC token is invalid"
    );

    let report = config.reported();
    let lines: Vec<&str> = report.lines().collect();
    let disconnect_at = lines
        .iter()
        .position(|line| *line == "request disconnect")
        .unwrap_or_else(|| panic!("no disconnect request: {report:?}"));
    let free_connect_at = lines
        .iter()
        .position(|line| *line == "request free_connect")
        .unwrap_or_else(|| panic!("no free_connect request: {report:?}"));
    assert!(
        disconnect_at < free_connect_at,
        "the release order is disconnect then free_connect: {report:?}"
    );
    assert_eq!(
        statement_records(&report),
        vec![(connection_id, 3, 0), (connection_id, 3, 0)],
        "disconnect and free_connect each report the per-connection counts: {report:?}"
    );
    let statement_lines: Vec<usize> = report
        .lines()
        .enumerate()
        .filter_map(|(index, line)| line.starts_with("statements ").then_some(index))
        .collect();
    assert_eq!(statement_lines.len(), 2, "two statements lines: {report:?}");
    assert!(
        statement_lines[0] > disconnect_at && statement_lines[0] < free_connect_at,
        "the first line follows the disconnect frame: {report:?}"
    );
    assert!(
        statement_lines[1] > free_connect_at,
        "the second line follows the free_connect frame: {report:?}"
    );

    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
