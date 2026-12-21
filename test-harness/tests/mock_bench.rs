// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the mock's `MOCK_SIDECAR_MODE=bench` and `bench-floor`.
//!
//! `bench` serves a prebuilt result and page from a process cache while `ok`
//! constructs them per request. These tests prove the two modes produce the
//! same captured rows and paging, that the bench result is non-empty, that the
//! floor control has no result set, and that the default `ok` mode is
//! unchanged. Every test installs one `SidecarConfig` for its process-global
//! mode and drops it before the next; the file runs with `--test-threads=1`.

use std::path::Path;

use flex_odbc_test_harness::*;

fn mock() -> SidecarConfig {
    SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))
}

fn many_rows_case() -> query_baselines::QueryCase {
    query_baselines::query_cases()
        .expect("query baselines load")
        .into_iter()
        .find(|case| case.name == "many_rows")
        .expect("the many_rows query case")
}

/// Allocate an environment and a connected DBC through the linked driver.
fn connected(driver: &dyn DriverApi) -> (SQLHANDLE, SQLHANDLE) {
    let (return_code, env) = driver.alloc_env();
    assert_eq!(return_code, SQL_SUCCESS, "alloc env");
    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS,
        "set ODBC version"
    );
    let (return_code, dbc) = driver.alloc_connect(env);
    assert_eq!(return_code, SQL_SUCCESS, "alloc connect");
    let mut input = b"DSN=mock;\0".to_vec();
    let mut output = [0u8; 128];
    let (return_code, _) = driver.driver_connect(dbc, &mut input, &mut output);
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "connect: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    (env, dbc)
}

fn exec_direct_text(driver: &dyn DriverApi, stmt: SQLHSTMT, sql: &[u8]) -> SQLRETURN {
    let mut text = sql.to_vec();
    driver.exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS as SQLINTEGER)
}

/// Execute `case` and fetch every row as ANSI text.
fn exec_direct_rows(
    driver: &dyn DriverApi,
    case: &query_baselines::QueryCase,
) -> Vec<Vec<Option<String>>> {
    let (env, dbc) = connected(driver);
    let (return_code, stmt) = driver.alloc_stmt(dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc stmt");

    let mut sql = case.sql.as_bytes().to_vec();
    sql.push(0);
    assert_eq!(
        exec_direct_text(driver, stmt, &sql),
        SQL_SUCCESS,
        "exec_direct: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let rows = fetch_rows(driver, stmt, case);
    release(driver, env, dbc, stmt);
    rows
}

/// Prepare and execute `case`, then fetch every row as ANSI text.
fn prepared_rows(
    driver: &dyn DriverApi,
    case: &query_baselines::QueryCase,
) -> Vec<Vec<Option<String>>> {
    let (env, dbc) = connected(driver);
    let (return_code, stmt) = driver.alloc_stmt(dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc stmt");

    let mut sql = case.sql.as_bytes().to_vec();
    sql.push(0);
    assert_eq!(
        driver.prepare(stmt, Some(sql.as_mut_slice()), SQL_NTS as SQLINTEGER),
        SQL_SUCCESS,
        "prepare: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        driver.execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let rows = fetch_rows(driver, stmt, case);
    release(driver, env, dbc, stmt);
    rows
}

/// Free the statement, connection, and environment a helper allocated.
fn release(driver: &dyn DriverApi, env: SQLHANDLE, dbc: SQLHANDLE, stmt: SQLHSTMT) {
    driver.free_handle(SQL_HANDLE_STMT, stmt);
    driver.free_handle(SQL_HANDLE_DBC, dbc);
    driver.free_handle(SQL_HANDLE_ENV, env);
}

fn fetch_rows(
    driver: &dyn DriverApi,
    stmt: SQLHSTMT,
    case: &query_baselines::QueryCase,
) -> Vec<Vec<Option<String>>> {
    let mut rows = Vec::new();
    loop {
        let return_code = driver.fetch(stmt);
        if return_code == SQL_NO_DATA {
            break;
        }
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "fetch row {}: {}",
            rows.len(),
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let mut row = Vec::new();
        for column in 1..=case.columns.len() as SQLUSMALLINT {
            let (return_code, text, _) = driver.get_data(stmt, column, SQL_C_CHAR, 256);
            assert!(
                return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
                "get_data column {column} of row {}: {}",
                rows.len(),
                driver.diagnostics(SQL_HANDLE_STMT, stmt)
            );
            row.push(text);
        }
        rows.push(row);
    }
    rows
}

/// `bench` returns the captured golden rows for every query family.
#[test]
fn mock_bench_golden_rows_match() {
    let config = mock();
    config.set_mode("bench");

    let cases = query_baselines::query_cases().expect("query baselines load");
    assert_eq!(cases.len(), 10, "unexpected golden query set");
    let outcomes = query_baseline_replay::run_query_cases(&LibraryDriver::default(), &cases);
    assert_eq!(outcomes.len(), cases.len());
    for outcome in &outcomes {
        assert!(
            outcome.result.is_ok(),
            "{}: {:?}",
            outcome.name,
            outcome.result
        );
    }

    // An unrecognized mode falls through to `ok`, so identical rows alone do
    // not prove the bench branch was taken. The mock reports `bench_build` only
    // when the bench cache builds an entry.
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("bench_build ")),
        "bench dispatch was not taken: the mock reported no bench_build line"
    );
}

/// The `bench` result is non-empty: `many_rows` fetches all 147 rows from one
/// 500-row page.
#[test]
fn mock_bench_is_not_empty() {
    let config = mock();
    config.set_mode("bench");

    let case = many_rows_case();
    let driver = LibraryDriver::default();
    let rows = exec_direct_rows(&driver, &case);
    assert_eq!(rows.len(), 147, "bench many_rows row count");

    // All 147 rows fit in one 500-row host page, so no `fetch` frame is sent.
    let fetches = config
        .reported()
        .lines()
        .filter(|line| line.starts_with("fetch "))
        .count();
    assert_eq!(fetches, 0, "147 rows fit one page and need no fetch");
    assert!(
        config
            .reported()
            .lines()
            .any(|line| line.starts_with("bench_build ")),
        "bench dispatch was not taken: the mock reported no bench_build line"
    );
}

/// `bench` prepared execute yields the same rows and paging as `ok`.
#[test]
fn mock_bench_prepared_execute_matches() {
    let case = many_rows_case();

    let (ok_rows, ok_fetches) = {
        let config = mock();
        let rows = prepared_rows(&LibraryDriver::default(), &case);
        let fetches = config
            .reported()
            .lines()
            .filter(|line| line.starts_with("fetch "))
            .count();
        (rows, fetches)
    };

    let (bench_rows, bench_fetches) = {
        let config = mock();
        config.set_mode("bench");
        let rows = prepared_rows(&LibraryDriver::default(), &case);
        let fetches = config
            .reported()
            .lines()
            .filter(|line| line.starts_with("fetch "))
            .count();
        assert!(
            config
                .reported()
                .lines()
                .any(|line| line.starts_with("bench_build ")),
            "bench dispatch was not taken: the mock reported no bench_build line"
        );
        (rows, fetches)
    };

    assert_eq!(bench_rows.len(), 147, "bench prepared row count");
    assert_eq!(bench_rows, ok_rows, "prepared rows differ from ok");
    assert_eq!(bench_fetches, ok_fetches, "prepared paging differs from ok");
    assert_eq!(bench_fetches, 0, "147 rows fit one page and need no fetch");
}

/// `bench-floor` is a successful reply with no result set.
#[test]
fn mock_bench_floor_is_empty() {
    let config = mock();
    config.set_mode("bench-floor");

    let case = many_rows_case();
    let driver = LibraryDriver::default();
    let (env, dbc) = connected(&driver);
    let (return_code, stmt) = driver.alloc_stmt(dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc stmt");

    let mut sql = case.sql.as_bytes().to_vec();
    sql.push(0);
    assert_eq!(
        exec_direct_text(&driver, stmt, &sql),
        SQL_SUCCESS,
        "floor exec_direct: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        driver.num_result_cols(stmt),
        (SQL_SUCCESS, 0),
        "floor result set must have no columns"
    );
    assert_eq!(
        driver.fetch(stmt),
        SQL_ERROR,
        "floor fetch must have no cursor"
    );
    // A successfully executed statement with no result set is 24000 (invalid
    // cursor state), the same as a non-query; HY010 is the never-executed path.
    assert!(
        driver.diagnostics(SQL_HANDLE_STMT, stmt).contains("24000"),
        "floor fetch diagnostic: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    release(&driver, env, dbc, stmt);
}

/// With no mode set, the default `ok` mode still returns the captured rows.
#[test]
fn mock_bench_default_ok_unchanged() {
    let config = mock();

    let cases = query_baselines::query_cases().expect("query baselines load");
    assert_eq!(cases.len(), 10, "unexpected golden query set");
    let outcomes = query_baseline_replay::run_query_cases(&LibraryDriver::default(), &cases);
    assert_eq!(outcomes.len(), cases.len());
    for outcome in &outcomes {
        assert!(
            outcome.result.is_ok(),
            "{}: {:?}",
            outcome.name,
            outcome.result
        );
    }

    // Default `ok` must never build the bench cache.
    assert!(
        !config
            .reported()
            .lines()
            .any(|line| line.starts_with("bench_build ")),
        "default ok mode unexpectedly built the bench cache"
    );
}
