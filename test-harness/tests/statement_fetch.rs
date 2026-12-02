//! SDK conformance: host-only `SQLFetch` behavior.
//!
//! The golden replay covers fetching a result set to its end, fetching before
//! execute, and empty result sets (`fetch_until_end`,
//! `fetch_before_exec_direct`, `fetch_empty_result_set`). This file keeps the
//! two cases a SQL Server capture cannot express: the `FetchRequest` path
//! (`fetch-batches` mode) and statement invalidation after a disconnect.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const NORMAL_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";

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
        SQL_SUCCESS
    );
}

#[test]
fn statement_fetch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- SQLDisconnect invalidates the live statement handle --------------
    // `disconnect_with_live_statement` is not replayable (it uses SQLPrepare,
    // which the replay runner does not map yet), so this stays host-only.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(fetch(stmt), SQL_INVALID_HANDLE);
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- has_more crosses the FetchRequest path ---------------------------
    // Mock-only: the capture runner sees one page per execute, not the host's
    // second request for continuation rows.
    config.set_mode("fetch-batches");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    execute(stmt, NORMAL_QUERY);

    // The first row is buffered by exec_direct; the remaining rows arrive
    // through a fetch request, and the cursor still ends after six rows.
    for _ in 0..6 {
        assert_eq!(fetch(stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    config.clear_mode();
}
