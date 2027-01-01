//! Green behavior-preservation guard for the MEM007-deferred-notice-queue-unbounded deferred teardown queue cap
//! spec (`docs/test-specs/phase-0/refactor-m7-deferred-queue-cap.md`).
//!
//! The fix caps `Sidecar.deferred` at `MAX_DEFERRED_NOTICES = 64` and reports a
//! dropped notice when the cap is reached. This crate cannot reach the deque or
//! the cap constant, so the red cap assertions are the in-crate unit tests the
//! spec requires. These tests guard the unchanged below-cap behavior end to end
//! against the mock sidecar's deterministic `async-hold-exec-direct` mode: one
//! thread holds a long `SQLExecDirect` on the round-trip slot, other statements
//! are freed with teardown notices queued below the cap, and the deferred
//! `free_stmt` frames are written after the query completes with no `08S01`
//! diagnostic on the environment.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
// A failure ceiling, not a latency expectation: a loaded runner can stall a
// freshly spawned mock child or its report write for more than a second.
const WAIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(5);

/// `SidecarConfig` mutates process-global `MOCK_SIDECAR_*` variables, so tests
/// in this binary serialize their whole body even if run in parallel.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mock() -> SidecarConfig {
    SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))
}

fn release_path(config: &SidecarConfig) -> PathBuf {
    let path = config.dir().join("async-release");
    config.set_env(
        "MOCK_SIDECAR_ASYNC_RELEASE",
        path.to_str().expect("UTF-8 temp release path"),
    );
    path
}

fn release(path: &Path) {
    std::fs::write(path, b"release").expect("write release marker");
}

fn remove_release(path: &Path) {
    drop(std::fs::remove_file(path));
}

fn connect(driver: &dyn DriverApi, dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver.driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "connect: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn allocate(driver: &dyn DriverApi) -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let (env_return, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(env_return, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    let (dbc_return, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(dbc_return, SQL_SUCCESS, "SQLAllocHandle(DBC)");
    connect(driver, dbc);
    let (stmt_return, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    (env, dbc, stmt)
}

fn free_all(driver: &dyn DriverApi, env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    let _ = driver.free_handle(SQL_HANDLE_STMT, stmt);
    let _ = driver.disconnect(dbc);
    let _ = driver.free_handle(SQL_HANDLE_DBC, dbc);
    let _ = driver.free_handle(SQL_HANDLE_ENV, env);
}

fn exec(driver: &dyn DriverApi, stmt: SQLHSTMT, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn report_count(config: &SidecarConfig, line: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|entry| *entry == line)
        .count()
}

fn wait_for_report_count(config: &SidecarConfig, line: &str, count: usize) {
    let deadline = Instant::now() + WAIT;
    loop {
        if report_count(config, line) >= count {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the mock never reported {line:?} {count} times; report:\n{}",
            config.reported()
        );
        std::thread::sleep(POLL);
    }
}

fn expect_no_environment_diagnostic(driver: &dyn DriverApi, env: SQLHENV, what: &str) {
    assert_eq!(
        driver.get_diag_field(SQL_HANDLE_ENV, env),
        (SQL_SUCCESS, 0),
        "{what}: a successful deferred free_stmt records no environment diagnostic"
    );
    assert_eq!(
        driver.get_diag_rec(SQL_HANDLE_ENV, env, 1),
        (SQL_NO_DATA, None),
        "{what}: record 1 is absent"
    );
}

fn assert_deferred_frames_follow_the_release(config: &SidecarConfig, count: usize) {
    wait_for_report_count(config, "request free_stmt", count);
    let report = config.reported();
    let lines: Vec<&str> = report.lines().collect();
    let released_at = lines
        .iter()
        .position(|line| *line == "async-hold released exec_direct")
        .unwrap_or_else(|| panic!("the mock did not report the release:\n{report}"));
    let first_free_at = lines
        .iter()
        .position(|line| *line == "request free_stmt")
        .unwrap_or_else(|| panic!("the mock never received free_stmt:\n{report}"));
    assert!(
        released_at < first_free_at,
        "the deferred free_stmt frames are written only after the query completes:\n{report}"
    );
    let free_lines = lines
        .iter()
        .filter(|line| **line == "request free_stmt")
        .count();
    assert_eq!(free_lines, count, "all deferred frames arrive:\n{report}");
    assert_eq!(report_count(config, "request exec_direct"), 1);
}

/// Freeing several statements while a synchronous query on another statement
/// holds the round-trip slot defers each `free_stmt` below the cap; after the
/// query completes the deferred frames are written and the environment records
/// no `08S01`.
#[test]
fn deferred_free_stmt_notices_are_written_after_the_held_query() {
    let _serial = serial();
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    let mut extra = Vec::new();
    for _ in 0..3 {
        let (return_code, handle) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
        extra.push(handle);
    }

    let stmt_addr = stmt as usize;
    std::thread::scope(|scope| {
        let query = scope.spawn(move || {
            let worker = LibraryDriver::default();
            let stmt = stmt_addr as SQLHSTMT;
            exec(&worker, stmt, "select 1")
        });
        wait_for_report_count(&config, "async-hold entered exec_direct", 1);
        assert_eq!(report_count(&config, "request free_stmt"), 0);

        for handle in extra {
            assert_eq!(
                driver.free_handle(SQL_HANDLE_STMT, handle),
                SQL_SUCCESS,
                "SQLFreeHandle(STMT): {}",
                driver.diagnostics(SQL_HANDLE_STMT, handle)
            );
        }
        assert_eq!(
            report_count(&config, "request free_stmt"),
            0,
            "a busy slot defers the free_stmt notices instead of sending them"
        );

        release(&release_file);
        let return_code = query.join().expect("query thread");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "exec: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
    });

    assert_deferred_frames_follow_the_release(&config, 3);
    expect_no_environment_diagnostic(&driver, env, "below-cap deferral");

    remove_release(&release_file);
    free_all(&driver, env, dbc, stmt);
}

/// A statement freed with `SQLFreeStmt(SQL_DROP)` while a synchronous query on
/// another statement holds the round-trip slot is also deferred and written
/// after the query, with no environment diagnostic.
#[test]
fn a_dropped_statement_is_deferred_until_the_held_query_completes() {
    let _serial = serial();
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let (drop_return, dropped) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(drop_return, SQL_SUCCESS, "SQLAllocHandle(STMT)");

    let stmt_addr = stmt as usize;
    std::thread::scope(|scope| {
        let query = scope.spawn(move || {
            let worker = LibraryDriver::default();
            let stmt = stmt_addr as SQLHSTMT;
            exec(&worker, stmt, "select 1")
        });
        wait_for_report_count(&config, "async-hold entered exec_direct", 1);
        assert_eq!(report_count(&config, "request free_stmt"), 0);

        assert_eq!(
            driver.free_stmt(dropped, SQL_DROP),
            SQL_SUCCESS,
            "SQLFreeStmt(SQL_DROP): {}",
            driver.diagnostics(SQL_HANDLE_STMT, dropped)
        );
        assert_eq!(
            report_count(&config, "request free_stmt"),
            0,
            "a busy slot defers the SQL_DROP notice instead of sending it"
        );

        release(&release_file);
        let return_code = query.join().expect("query thread");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "exec: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
    });

    assert_deferred_frames_follow_the_release(&config, 1);
    expect_no_environment_diagnostic(&driver, env, "SQL_DROP deferral");

    remove_release(&release_file);
    free_all(&driver, env, dbc, stmt);
}
