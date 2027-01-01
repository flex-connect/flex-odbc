//! Green behavior-preservation guard for the MEM008-detached-async-worker-thread async worker pin spec
//! (`docs/test-specs/phase-0/refactor-m8-async-worker-pin.md`).
//!
//! The fix pins the host module before `start_worker` spawns the detached
//! `flex-odbc-async` thread. `platform::pinned_sites()` is `pub(crate)` and
//! `#[cfg(test)]`, so this crate cannot observe the pin bit; the red pin
//! assertion is the in-crate unit test required by the spec. These tests guard
//! the behavior-preservation contract end to end against the mock sidecar's
//! deterministic `async-hold-exec-direct` mode: an async `SQLExecDirect` still
//! returns `SQL_STILL_EXECUTING`, sends one request, completes with the same
//! final code and result shape, and reports the same diagnostics.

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

fn allocate_async(driver: &dyn DriverApi) -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let (env_return, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(env_return, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    let (dbc_return, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(dbc_return, SQL_SUCCESS, "SQLAllocHandle(DBC)");
    connect(driver, dbc);
    let (stmt_return, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    let set_return = driver.set_stmt_attr(stmt, SQL_ATTR_ASYNC_ENABLE, 1isize as SQLPOINTER, 0);
    assert_eq!(
        set_return,
        SQL_SUCCESS,
        "enable async: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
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

fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        if report_count(config, line) >= 1 {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the mock never reported {line:?}; report:\n{}",
            config.reported()
        );
        std::thread::sleep(POLL);
    }
}

fn poll_original<F>(mut call: F) -> SQLRETURN
where
    F: FnMut() -> SQLRETURN,
{
    let deadline = Instant::now() + WAIT;
    loop {
        let return_code = call();
        if return_code != SQL_STILL_EXECUTING {
            return return_code;
        }
        assert!(
            Instant::now() < deadline,
            "the original function never completed"
        );
        std::thread::sleep(POLL);
    }
}

/// An async success still starts one worker request, reports
/// `SQL_STILL_EXECUTING` while held, completes with `SQL_SUCCESS`, installs
/// its result, and leaves no diagnostic record.
#[test]
fn async_exec_direct_success_is_unchanged() {
    let _serial = serial();
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate_async(&driver);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");
    // Repeated polls while the worker is held stay in flight and start no
    // second request.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    assert_eq!(
        driver.get_diag_field(SQL_HANDLE_STMT, stmt),
        (SQL_SUCCESS, 0)
    );

    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS,
        "exec: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    assert_eq!(
        driver.get_diag_field(SQL_HANDLE_STMT, stmt),
        (SQL_SUCCESS, 0)
    );
    assert!(
        config
            .reported()
            .contains("async-hold released exec_direct"),
        "report:\n{}",
        config.reported()
    );

    remove_release(&release_file);
    free_all(&driver, env, dbc, stmt);
}

/// A failing async operation still returns `SQL_ERROR` with the sidecar
/// SQLSTATE as its single diagnostic record.
#[test]
fn async_exec_direct_failure_diagnostics_are_unchanged() {
    let _serial = serial();
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate_async(&driver);

    assert_eq!(exec(&driver, stmt, "FAIL select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");
    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "FAIL select 1")),
        SQL_ERROR
    );
    let diagnostic = driver.diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        diagnostic.starts_with("42000"),
        "expected 42000, got {diagnostic}"
    );
    assert_eq!(
        driver.get_diag_field(SQL_HANDLE_STMT, stmt),
        (SQL_SUCCESS, 1)
    );
    assert_eq!(report_count(&config, "request exec_direct"), 1);

    remove_release(&release_file);
    free_all(&driver, env, dbc, stmt);
}
