// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: sidecar-backed `SQLMoreResults` failure mapping.
//!
//! The captured `more_results_*` scenarios replay through the golden suite.
//! This file keeps the request-path error contract the mock can exercise
//! directly: a sidecar rejection is mapped through the operation reply, an
//! unrelated or empty operation reply is `HY000`, a missed query deadline is
//! `HYT00`, and a transport failure is `08S01` with the sidecar shut down.

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const BATCH_QUERY: &[u8] = b"select customer_id from customers where customer_id <= 2 order by customer_id; select customer_id, name from customers where customer_id <= 2 order by customer_id\0";
const UNAVAILABLE_COUNT_BATCH: &[u8] = b"select customer_id from customers where customer_id <= 2 order by customer_id; update row_count_unavailable set name = name where id = 99\0";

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

fn exec_direct_batch(stmt: SQLHSTMT) {
    let mut text = BATCH_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn prepare_batch(stmt: SQLHSTMT) {
    let mut text = BATCH_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn statement_more_results() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- a sidecar rejection is mapped through the operation reply ---------
    config.set_mode("more-results-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock more_results failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_direct_batch(stmt);
    assert_eq!(more_results(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "more-results-fail");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after fail");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after fail");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after fail");
    config.clear_mode();
    drop(fail_state);

    // --- an unrelated reply body is a protocol error, HY000 ---------------
    config.set_mode("more-results-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_direct_batch(stmt);
    assert_eq!(more_results(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "more-results-wrong-body");
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after wrong body",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after wrong body",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after wrong body",
    );

    // --- a successful operation with no payload is HY000 -------------------
    config.set_mode("more-results-empty");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_direct_batch(stmt);
    assert_eq!(more_results(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "more-results-empty");
    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after empty");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after empty");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after empty");

    // --- a missed query deadline is HYT00 and the session stays usable ----
    config.set_mode("hang-more-results");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_direct_batch(stmt);
    // SAFETY: the statement handle is live and integer attributes pass the
    // value in ValuePtr.
    assert_eq!(
        unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, 1 as SQLPOINTER, 0) },
        SQL_SUCCESS
    );
    let started = std::time::Instant::now();
    assert_eq!(
        more_results(stmt),
        SQL_ERROR,
        "a hung more_results times out"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the query deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYT00",
        "more_results query deadline",
    );
    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after HYT00");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after HYT00");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after HYT00");

    // --- a transport failure is 08S01 and shuts the sidecar down ----------
    // The mock exits after the successful execute reply, so the following
    // more_results request finds the channel gone.
    config.set_mode("die-after-execute");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    prepare_batch(stmt);
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(more_results(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "more_results after sidecar exit",
    );
    assert!(
        process_exited(pid),
        "a transport failure during more_results must leave the sidecar exited"
    );
    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after 08S01");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after 08S01");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after 08S01");
}

#[test]
fn statement_more_results_unavailable_count_caches_minus_one() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let mut text = UNAVAILABLE_COUNT_BATCH.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // The first result set reports "not available".
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));

    // The row-count-only result suppresses its count, so the host caches "not
    // available" rather than the zero-row searched-DML SQL_NO_DATA rule.
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));

    // The batch is exhausted afterwards.
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
