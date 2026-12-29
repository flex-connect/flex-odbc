//! SDK conformance: statement-level asynchronous execution (Phase 5).
//!
//! These tests drive the linked SDK against the mock sidecar's deterministic
//! `async-hold-*` mode. The release-file protocol keeps every hold observable
//! without wall-clock sleeps. Process-global mock variables are mutated, so
//! run with `--test-threads=1`.

#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_INTEGER, SQL_VARCHAR};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
// A failure ceiling, not a latency expectation: a loaded CI runner can stall a
// freshly spawned mock child or its report write for more than a second.
const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(5);

fn mock() -> SidecarConfig {
    SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))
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

fn set_stmt_value(
    driver: &dyn DriverApi,
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    value: isize,
) -> SQLRETURN {
    driver.set_stmt_attr(stmt, attribute, value as SQLPOINTER, 0)
}

fn set_connect_value(
    driver: &dyn DriverApi,
    dbc: SQLHDBC,
    attribute: SQLINTEGER,
    value: isize,
) -> SQLRETURN {
    driver.set_connect_attr(dbc, attribute, value as SQLPOINTER, 0)
}

fn async_on(driver: &dyn DriverApi, stmt: SQLHSTMT) -> SQLRETURN {
    set_stmt_value(driver, stmt, SQL_ATTR_ASYNC_ENABLE, 1)
}

fn exec(driver: &dyn DriverApi, stmt: SQLHSTMT, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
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

fn wait_for_report_count(config: &SidecarConfig, line: &str, count: usize) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        let seen = config
            .reported()
            .lines()
            .filter(|entry| *entry == line)
            .count();
        if seen >= count {
            return;
        }
        std::thread::sleep(POLL);
    }
    panic!(
        "the mock never reported {line:?} {count} times; report:\n{}",
        config.reported()
    );
}

fn wait_for_report(config: &SidecarConfig, line: &str) {
    wait_for_report_count(config, line, 1);
}

fn report_count(config: &SidecarConfig, line: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|entry| *entry == line)
        .count()
}

fn expect_diag(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    state: &str,
    what: &str,
) {
    let diagnostic = driver.diagnostics(handle_type, handle);
    assert!(
        diagnostic.starts_with(state),
        "{what}: expected {state}, got {diagnostic}"
    );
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

/// Start an async exec after a cancel and wait until the mock reports it
/// entered the hold. The server keeps its data slot busy until the cancelled
/// handler really returns, so the first attempt can complete with `HY010`
/// without ever reaching the mock; retry that attempt within `WAIT`.
fn start_async_exec_after_cancel(
    driver: &dyn DriverApi,
    stmt: SQLHSTMT,
    config: &SidecarConfig,
    expected_entered: usize,
) {
    let deadline = Instant::now() + WAIT;
    loop {
        assert_eq!(exec(driver, stmt, "select 1"), SQL_STILL_EXECUTING);
        loop {
            if report_count(config, "async-hold entered exec_direct") >= expected_entered {
                return;
            }
            let polled = exec(driver, stmt, "select 1");
            if polled == SQL_STILL_EXECUTING {
                assert!(
                    Instant::now() < deadline,
                    "the async exec after cancel never reached the mock; report:\n{}",
                    config.reported()
                );
                std::thread::sleep(POLL);
                continue;
            }
            // The worker finished before reaching the mock. HY010 means the
            // cancelled handler still held the server's data slot: retry.
            let diagnostic = driver.diagnostics(SQL_HANDLE_STMT, stmt);
            assert!(
                polled == SQL_ERROR && diagnostic.starts_with("HY010") && Instant::now() < deadline,
                "the async exec after cancel completed unexpectedly: {polled}: {diagnostic}"
            );
            break;
        }
    }
}

fn poll_complete_async(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    let deadline = Instant::now() + WAIT;
    loop {
        let mut code: SQLRETURN = -999;
        let return_code = driver.complete_async(handle_type, handle, Some(&mut code));
        assert_eq!(
            return_code, SQL_SUCCESS,
            "SQLCompleteAsync must return SQL_SUCCESS while polling: code={code}"
        );
        assert_ne!(
            code, SQL_NO_DATA,
            "SQLCompleteAsync lost the in-flight operation"
        );
        if code != SQL_STILL_EXECUTING {
            return code;
        }
        assert!(
            Instant::now() < deadline,
            "SQLCompleteAsync never completed the operation"
        );
        std::thread::sleep(POLL);
    }
}

fn info_u32(
    driver: &dyn DriverApi,
    dbc: SQLHDBC,
    info_type: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
) -> (SQLRETURN, u32, SQLSMALLINT) {
    let (return_code, bytes, length) = driver.get_info(dbc, info_type, buffer_length, false);
    let value = bytes
        .get(..4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .unwrap_or(0);
    (return_code, value, length)
}

#[test]
fn sql_async_mode_and_complete_async_validation() {
    let config = mock();
    let driver = LibraryDriver::default();
    let (env_return, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(env_return, SQL_SUCCESS);
    let (dbc_return, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(dbc_return, SQL_SUCCESS);

    // --- SQL_ASYNC_MODE is host-owned, 4 bytes, pre-connect and post-disconnect.
    let (return_code, value, length) = info_u32(&driver, dbc, SQL_ASYNC_MODE, 4);
    assert_eq!(return_code, SQL_SUCCESS, "pre-connect SQL_ASYNC_MODE");
    assert_eq!(value, SQL_AM_STATEMENT);
    assert_eq!(length, 4);
    let (return_code, null_bytes, length) = driver.get_info(dbc, SQL_ASYNC_MODE, 4, true);
    assert_eq!(return_code, SQL_SUCCESS);
    assert!(null_bytes.is_empty() || null_bytes.starts_with(&2u32.to_le_bytes()));
    assert_eq!(length, 4);
    let (return_code, value, length) = info_u32(&driver, dbc, SQL_ASYNC_MODE, -1);
    assert_eq!(return_code, SQL_SUCCESS, "numeric ignores BufferLength");
    assert_eq!(value, SQL_AM_STATEMENT);
    assert_eq!(length, 4);

    connect(&driver, dbc);
    let (return_code, value, length) = info_u32(&driver, dbc, SQL_ASYNC_MODE, 4);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, SQL_AM_STATEMENT);
    assert_eq!(length, 4);
    assert_eq!(
        report_count(&config, "request get_info"),
        0,
        "SQL_ASYNC_MODE is host-local and sends no get_info request"
    );

    let (stmt_return, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // --- SQLCompleteAsync validate order and return codes.
    let mut sentinel: SQLRETURN = -999;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, None),
        SQL_ERROR,
        "null AsyncRetCodePtr"
    );
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut sentinel)),
        SQL_ERROR,
        "statement with async OFF"
    );
    assert_eq!(sentinel, -999);
    assert_eq!(
        driver.complete_async(SQL_HANDLE_DBC, dbc, Some(&mut sentinel)),
        SQL_ERROR,
        "valid DBC"
    );
    assert_eq!(
        set_connect_value(&driver, dbc, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    assert_eq!(
        driver.complete_async(SQL_HANDLE_DBC, dbc, Some(&mut sentinel)),
        SQL_ERROR,
        "valid DBC even with connection async ON"
    );
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut sentinel)),
        SQL_NO_DATA,
        "no operation in progress with async ON"
    );
    assert_eq!(sentinel, -999, "NO_DATA writes nothing");

    for (handle_type, handle, label) in [
        (SQL_HANDLE_STMT, std::ptr::null_mut(), "null handle"),
        (SQL_HANDLE_DBC, stmt, "DBC type with statement"),
        (SQL_HANDLE_STMT, dbc, "STMT type with connection"),
        (99, stmt, "unknown handle type"),
    ] {
        assert_eq!(
            driver.complete_async(handle_type, handle, Some(&mut sentinel)),
            SQL_INVALID_HANDLE,
            "{label}"
        );
    }
    let (freed_return, freed) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(freed_return, SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, freed, Some(&mut sentinel)),
        SQL_INVALID_HANDLE,
        "freed statement"
    );
    let (number_return, number) = driver.get_diag_field(SQL_HANDLE_STMT, stmt);
    assert_eq!(number_return, SQL_SUCCESS);
    assert_eq!(number, 0, "SQLCompleteAsync posts no diagnostic");

    // --- Export and SQLGetFunctions report SQLCOMPLETEASYNC and its bitmap bit.
    let (functions_return, individual) = driver.get_functions(dbc, SQL_API_SQLCOMPLETEASYNC);
    assert_eq!(functions_return, SQL_SUCCESS);
    assert_eq!(individual, vec![SQL_TRUE]);
    let (functions_return, bitmap) = driver.get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS);
    assert_eq!(functions_return, SQL_SUCCESS);
    let word = SQL_API_SQLCOMPLETEASYNC as usize >> 4;
    let bit = SQL_API_SQLCOMPLETEASYNC as usize & 0xF;
    assert_ne!(bitmap[word] & (1u16 << bit), 0);
    assert_eq!(report_count(&config, "request get_info"), 0);

    // --- Post-disconnect SQL_ASYNC_MODE is 08003.
    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    let (return_code, _, _) = driver.get_info(dbc, SQL_ASYNC_MODE, 4, false);
    assert_eq!(return_code, SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "post-disconnect SQL_ASYNC_MODE",
    );
    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    let _ = (config, free_all);
}

fn report_count_prefix(config: &SidecarConfig, prefix: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|entry| entry.starts_with(prefix))
        .count()
}

fn wide(text: &str) -> Vec<SQLWCHAR> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn remove_release(path: &Path) {
    drop(std::fs::remove_file(path));
}

#[test]
fn async_exec_direct_polling_completes() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");
    // Repeated polls while held return SQL_STILL_EXECUTING, and only one
    // sidecar request was started.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    assert_eq!(report_count(&config, "request exec_direct"), 1);

    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS,
        "exec: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    assert!(
        config
            .reported()
            .contains("async-hold released exec_direct")
    );
    remove_release(&release_file);

    // The first delivery cleared the in-flight record; the next call starts a
    // new asynchronous operation.
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered exec_direct", 2);
    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request exec_direct"), 2);

    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_complete_async_polling_completes() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");

    // Validation failures do not disturb the operation.
    let _ = &dbc;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, None),
        SQL_ERROR
    );
    assert_eq!(
        driver.complete_async(SQL_HANDLE_DBC, stmt, Some(&mut (-999))),
        SQL_INVALID_HANDLE
    );

    let mut code: SQLRETURN = -999;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut code)),
        SQL_SUCCESS
    );
    assert_eq!(code, SQL_STILL_EXECUTING);
    let (number_return, number) = driver.get_diag_field(SQL_HANDLE_STMT, stmt);
    assert_eq!(number_return, SQL_SUCCESS);
    assert_eq!(number, 0);

    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    let mut sentinel: SQLRETURN = -999;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut sentinel)),
        SQL_NO_DATA
    );
    assert_eq!(sentinel, -999);
    remove_release(&release_file);

    // The next operation's final code and diagnostics arrive through
    // SQLCompleteAsync, and SQLCompleteAsync posts no record of its own.
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    let mut fail = b"FAIL select 1\0".to_vec();
    assert_eq!(
        driver.exec_direct(stmt, Some(fail.as_mut_slice()), NTS),
        SQL_STILL_EXECUTING
    );
    wait_for_report_count(&config, "async-hold entered exec_direct", 2);
    let mut code: SQLRETURN = 0;
    let rc = driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut code));
    assert_eq!(rc, SQL_SUCCESS);
    assert_eq!(code, SQL_STILL_EXECUTING);
    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "42000", "async error");
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut sentinel)),
        SQL_NO_DATA
    );
    assert_eq!(sentinel, -999);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "42000",
        "SQLCompleteAsync must not clear the operation diagnostic",
    );
    remove_release(&release_file);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_final_codes_success_with_info_and_no_data() {
    let driver = LibraryDriver::default();

    // Success with info: stale diagnostics are cleared and the warning arrives.
    let config = mock();
    config.set_mode("exec-success-with-info");
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    let final_code = poll_original(|| exec(&driver, stmt, "select 1"));
    assert_eq!(final_code, SQL_SUCCESS_WITH_INFO);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "01S02", "async SWI");
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    free_all(&driver, env, dbc, stmt);
    drop(config);

    // No data: the final return code is SQL_NO_DATA with no diagnostic.
    let config = mock();
    config.set_mode("exec-no-data");
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    assert_eq!(
        exec(&driver, stmt, "update customers set name = 'x' where 1 = 0"),
        SQL_STILL_EXECUTING
    );
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "update customers set name = 'x' where 1 = 0")),
        SQL_NO_DATA
    );
    assert_eq!(
        driver.get_diag_rec(SQL_HANDLE_STMT, stmt, 1),
        (SQL_NO_DATA, None)
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_prepare_and_execute_async() {
    let config = mock();
    config.set_mode("async-hold");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    // Wide prepare starts a prepare request on the worker.
    let mut units =
        wide("select customer_id from customers where customer_id <= 2 order by customer_id");
    assert_eq!(
        unsafe { SQLPrepareW(stmt, units.as_mut_ptr(), NTS) },
        SQL_STILL_EXECUTING
    );
    wait_for_report(&config, "async-hold entered prepare");
    assert_eq!(
        unsafe { SQLPrepareW(stmt, units.as_mut_ptr(), NTS) },
        SQL_STILL_EXECUTING
    );
    assert_eq!(report_count(&config, "request prepare"), 1);
    release(&release_file);
    assert_eq!(
        poll_original(|| unsafe { SQLPrepareW(stmt, units.as_mut_ptr(), NTS) }),
        SQL_SUCCESS,
        "prepare: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    remove_release(&release_file);

    // Execute the prepared statement asynchronously.
    assert_eq!(driver.execute(stmt), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered execute");
    assert_eq!(driver.execute(stmt), SQL_STILL_EXECUTING);
    assert_eq!(report_count(&config, "request execute"), 1);
    release(&release_file);
    assert_eq!(
        poll_original(|| driver.execute(stmt)),
        SQL_SUCCESS,
        "execute: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    remove_release(&release_file);

    // Closing the cursor restores the prepared state; re-execute is async and
    // still prepared.
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(driver.execute(stmt), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered execute", 2);
    release(&release_file);
    assert_eq!(poll_original(|| driver.execute(stmt)), SQL_SUCCESS);
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(report_count(&config, "request execute"), 2);
    remove_release(&release_file);

    // An open cursor makes SQLPrepare fail synchronously with no request.
    let mut ansi = b"select 1\0".to_vec();
    let prepare_before = report_count(&config, "request prepare");
    assert_eq!(
        driver.prepare(stmt, Some(ansi.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "prepare open cursor",
    );
    assert_eq!(report_count(&config, "request prepare"), prepare_before);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // ANSI SQLPrepare is asynchronous on the held prepare request.
    assert_eq!(
        driver.prepare(stmt, Some(ansi.as_mut_slice()), NTS),
        SQL_STILL_EXECUTING
    );
    wait_for_report_count(&config, "async-hold entered prepare", 2);
    release(&release_file);
    assert_eq!(
        poll_original(|| driver.prepare(stmt, Some(ansi.as_mut_slice()), NTS)),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&config, "request prepare"), prepare_before + 1);
    remove_release(&release_file);

    // SQLExecute on an unprepared statement is a synchronous HY010.
    let (second_return, second) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(second_return, SQL_SUCCESS);
    assert_eq!(async_on(&driver, second), SQL_SUCCESS);
    let execute_before = report_count(&config, "request execute");
    assert_eq!(driver.execute(second), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        second,
        "HY010",
        "execute unprepared",
    );
    assert_eq!(report_count(&config, "request execute"), execute_before);

    // A stale statement handle is rejected synchronously before any request.
    let (stale_return, stale) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stale_return, SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, stale), SQL_SUCCESS);
    assert_eq!(exec(&driver, stale, "select 1"), SQL_INVALID_HANDLE);
    assert_eq!(report_count(&config, "request exec_direct"), 0);

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_polling_ignores_arguments() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");
    assert_eq!(
        driver.exec_direct(stmt, None, NTS),
        SQL_STILL_EXECUTING,
        "null text while in flight is ignored"
    );
    let mut negative = b"select 2\0".to_vec();
    assert_eq!(
        driver.exec_direct(stmt, Some(negative.as_mut_slice()), -5),
        SQL_STILL_EXECUTING,
        "negative length while in flight is ignored"
    );
    assert_eq!(
        exec(&driver, stmt, "FAIL select 3"),
        SQL_STILL_EXECUTING,
        "different text while in flight is ignored"
    );
    assert_eq!(report_count(&config, "request exec_direct"), 1);

    // SQLCompleteAsync validates only the handle, handle type, and pointer.
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, None),
        SQL_ERROR
    );
    let mut code: SQLRETURN = 0;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, dbc, Some(&mut code)),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut code)),
        SQL_SUCCESS
    );
    assert_eq!(code, SQL_STILL_EXECUTING);

    release(&release_file);
    assert_eq!(
        poll_original(|| driver.exec_direct(stmt, None, -5)),
        SQL_SUCCESS,
        "the poll's invalid arguments do not replace the final code"
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    remove_release(&release_file);

    // After completion arguments validate normally and send no request.
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(driver.exec_direct(stmt, None, NTS), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "null text after completion",
    );
    assert_eq!(
        driver.exec_direct(stmt, Some(negative.as_mut_slice()), -5),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "bad length after completion",
    );
    assert_eq!(report_count(&config, "request exec_direct"), 1);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_validation_errors_return_synchronously() {
    let config = mock();
    config.set_mode("async-hold");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    // Open cursor gate: executed synchronously before async is enabled. The
    // release file keeps the mock's async-hold from waiting for its cap even
    // though the host path here is synchronous.
    release(&release_file);
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_SUCCESS);
    remove_release(&release_file);
    let exec_before = report_count(&config, "request exec_direct");
    let prepare_before = report_count(&config, "request prepare");
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    let mut open_cursor_sql = b"select 2\0".to_vec();
    assert_eq!(
        driver.prepare(stmt, Some(open_cursor_sql.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "open cursor prepare",
    );
    assert_eq!(report_count(&config, "request prepare"), prepare_before);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // Pointer and length validation.
    assert_eq!(driver.exec_direct(stmt, None, NTS), SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY009", "null text");
    let mut text = b"select 1\0".to_vec();
    assert_eq!(
        driver.exec_direct(stmt, Some(text.as_mut_slice()), 0),
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY090", "zero length");
    assert_eq!(
        driver.exec_direct(stmt, Some(text.as_mut_slice()), -7),
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY090", "negative length");
    assert_eq!(driver.prepare(stmt, None, NTS), SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY009", "prepare null text");
    assert_eq!(
        driver.prepare(stmt, Some(text.as_mut_slice()), -7),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "prepare negative length",
    );
    assert_eq!(report_count(&config, "request exec_direct"), exec_before);
    assert_eq!(report_count(&config, "request prepare"), prepare_before);

    // Parameter conversion error: 22018 before any request.
    let binding = parameter_baselines::ParameterBinding {
        number: 1,
        input_output_type: SQL_PARAM_INPUT,
        value_type: SQL_C_CHAR,
        parameter_type: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        value: parameter_baselines::ParameterValue::Text("x".to_owned()),
    };
    assert_eq!(driver.bind_parameter_value(stmt, &binding), SQL_SUCCESS);
    assert_eq!(exec(&driver, stmt, "select ?"), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "22018",
        "parameter conversion",
    );
    assert_eq!(report_count(&config, "request exec_direct"), exec_before);
    assert_eq!(driver.free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);

    // Data-at-execution entry path returns SQL_NEED_DATA synchronously.
    assert_eq!(
        driver.bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            10,
            0,
            ParameterValuePointer::Token(7),
            Some(10),
            Some(SQL_DATA_AT_EXEC),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, stmt, "select ?"), SQL_NEED_DATA);
    assert_eq!(report_count(&config, "request exec_direct"), exec_before);
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(report_count(&config, "request cancel"), 0);
    assert_eq!(driver.free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);

    // Cursor attribute gate on a prepared statement is still synchronous.
    let (second_return, second) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(second_return, SQL_SUCCESS);
    let mut prepared = b"select 1\0".to_vec();
    release(&release_file);
    assert_eq!(
        driver.prepare(second, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    assert_eq!(async_on(&driver, second), SQL_SUCCESS);
    assert_eq!(
        set_stmt_value(&driver, second, SQL_ATTR_CONCURRENCY, SQL_CONCUR_READ_ONLY),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        second,
        "HY011",
        "prepared attr gate",
    );
    assert_eq!(report_count(&config, "request set_attribute"), 0);

    // Only once validation passes does the sidecar request start. The earlier
    // synchronous execute was held too (the mock holds the wire operation), so
    // this is the second entered marker.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered exec_direct", 2);
    assert_eq!(
        report_count(&config, "request exec_direct"),
        exec_before + 1
    );
    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

const INDEX_ALL: SQLUSMALLINT = 1;
const QUICK: SQLUSMALLINT = 0;
const SCOPE_CURROW: SQLSMALLINT = 0;
const BEST_ROWID: SQLSMALLINT = 1;
const SQL_ALL_TYPES: SQLSMALLINT = 0;

fn catalog_call(driver: &dyn DriverApi, stmt: SQLHSTMT, call: &str) -> SQLRETURN {
    match call {
        "tables" => driver.tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        "columns" => driver.columns(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        "primary_keys" => driver.primary_keys(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
        ),
        "primary_keys_null" => driver.primary_keys(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        "foreign_keys" => driver.foreign_keys(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"orders"),
        ),
        "statistics" => driver.statistics(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            INDEX_ALL,
            QUICK,
        ),
        "special_columns" => driver.special_columns(
            stmt,
            BEST_ROWID,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            SCOPE_CURROW,
            SQL_NO_NULLS,
        ),
        "procedures" => driver.procedures(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        "procedure_columns" => driver.procedure_columns(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        "table_privileges" => driver.table_privileges(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
        ),
        "column_privileges" => driver.column_privileges(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::nts(b"customers"),
            FilterArg::null(),
        ),
        "tables_w" => {
            let mut table = wide("customers");
            unsafe {
                SQLTablesW(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                )
            }
        }
        "columns_w" => {
            let mut table = wide("customers");
            unsafe {
                SQLColumnsW(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                )
            }
        }
        "primary_keys_w" => {
            let mut table = wide("customers");
            unsafe {
                SQLPrimaryKeysW(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    SQL_NTS,
                )
            }
        }
        other => panic!("unknown catalog call {other}"),
    }
}

#[test]
fn async_catalog_functions_async() {
    let config = mock();
    config.set_mode("async-hold");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    let calls = [
        ("tables", "get_tables"),
        ("columns", "get_columns"),
        ("primary_keys", "get_primary_keys"),
        ("foreign_keys", "get_foreign_keys"),
        ("statistics", "get_statistics"),
        ("special_columns", "get_special_columns"),
        ("procedures", "get_procedures"),
        ("procedure_columns", "get_procedure_columns"),
        ("table_privileges", "get_table_privileges"),
        ("column_privileges", "get_column_privileges"),
        ("tables_w", "get_tables"),
        ("columns_w", "get_columns"),
        ("primary_keys_w", "get_primary_keys"),
    ];
    let mut entered: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut requested: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();

    for (call, wire) in calls {
        let entered_count = entered.entry(wire).or_default();
        *entered_count += 1;
        let requested_count = requested.entry(wire).or_default();
        *requested_count += 1;

        assert_eq!(
            catalog_call(&driver, stmt, call),
            SQL_STILL_EXECUTING,
            "initial {call}"
        );
        wait_for_report_count(
            &config,
            &format!("async-hold entered {wire}"),
            *entered_count,
        );
        assert_eq!(
            catalog_call(&driver, stmt, call),
            SQL_STILL_EXECUTING,
            "poll {call}"
        );
        assert_eq!(
            report_count(&config, &format!("request {wire}")),
            *requested_count,
            "one request per {call}"
        );
        release(&release_file);
        assert_eq!(
            poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
            SQL_SUCCESS,
            "{call}: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        remove_release(&release_file);
        assert_eq!(
            report_count(&config, &format!("request {wire}")),
            *requested_count
        );
        // Close the catalog cursor before the next call.
        assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    }

    // Open cursor gate stays synchronous with no request.
    assert_eq!(catalog_call(&driver, stmt, "tables"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered get_tables", 3);
    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    let before = report_count(&config, "request get_tables");
    assert_eq!(catalog_call(&driver, stmt, "tables"), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "catalog open cursor",
    );
    assert_eq!(report_count(&config, "request get_tables"), before);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // Required-name validation stays synchronous with no request.
    let before = report_count(&config, "request get_primary_keys");
    assert_eq!(catalog_call(&driver, stmt, "primary_keys_null"), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "primary keys null table",
    );
    assert_eq!(report_count(&config, "request get_primary_keys"), before);

    free_all(&driver, env, dbc, stmt);
}

#[allow(clippy::too_many_arguments)]
fn raw_describe_param(
    stmt: SQLHSTMT,
    number: SQLUSMALLINT,
    data_type: &mut SQLSMALLINT,
    size: &mut SQLULEN,
    decimal: &mut SQLSMALLINT,
    nullable: &mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the statement and output cells are live for the call.
    unsafe { SQLDescribeParam(stmt, number, data_type, size, decimal, nullable) }
}

#[test]
fn async_describe_param_async() {
    let config = mock();
    config.set_mode("async-hold-describe-param");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let mut prepared = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        driver.prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    let mut data_type: SQLSMALLINT = 0;
    let mut size: SQLULEN = 0;
    let mut decimal: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;

    assert_eq!(
        raw_describe_param(
            stmt,
            1,
            &mut data_type,
            &mut size,
            &mut decimal,
            &mut nullable
        ),
        SQL_STILL_EXECUTING
    );
    wait_for_report(&config, "async-hold entered describe_param");
    // While in flight the original function ignores its argument values.
    assert_eq!(
        raw_describe_param(
            stmt,
            0,
            &mut data_type,
            &mut size,
            &mut decimal,
            &mut nullable
        ),
        SQL_STILL_EXECUTING
    );
    assert_eq!(report_count(&config, "request describe_param"), 1);
    release(&release_file);
    assert_eq!(
        poll_original(|| raw_describe_param(
            stmt,
            1,
            &mut data_type,
            &mut size,
            &mut decimal,
            &mut nullable
        )),
        SQL_SUCCESS,
        "describe_param: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data_type, SQL_VARCHAR);
    assert_eq!(size, 10);
    assert_eq!(decimal, 0);
    assert_eq!(nullable, SQL_NULLABLE);
    remove_release(&release_file);

    // After delivery parameter validation runs again and sends no request.
    assert_eq!(
        raw_describe_param(
            stmt,
            0,
            &mut data_type,
            &mut size,
            &mut decimal,
            &mut nullable
        ),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "parameter number 0",
    );
    assert_eq!(report_count(&config, "request describe_param"), 1);

    // Not-prepared gate is synchronous.
    let (second_return, second) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(second_return, SQL_SUCCESS);
    assert_eq!(async_on(&driver, second), SQL_SUCCESS);
    assert_eq!(
        raw_describe_param(
            second,
            1,
            &mut data_type,
            &mut size,
            &mut decimal,
            &mut nullable
        ),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        second,
        "HY010",
        "describe unprepared",
    );
    assert_eq!(report_count(&config, "request describe_param"), 1);

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_more_results_and_host_local_synchronous() {
    let config = mock();
    config.set_mode("async-hold-more-results");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let batch = "select customer_id from customers where customer_id <= 2 order by customer_id; select customer_id, name from customers where customer_id <= 2 order by customer_id";
    assert_eq!(exec(&driver, stmt, batch), SQL_SUCCESS);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    assert_eq!(driver.more_results(stmt), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered more_results");
    assert_eq!(driver.more_results(stmt), SQL_STILL_EXECUTING);
    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS,
        "more_results: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.num_result_cols(stmt), (SQL_SUCCESS, 2));
    remove_release(&release_file);

    assert_eq!(driver.more_results(stmt), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered more_results", 2);
    release(&release_file);
    assert_eq!(poll_original(|| driver.more_results(stmt)), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request more_results"), 2);
    remove_release(&release_file);

    // Never executed is host-local SQL_NO_DATA with no request.
    let (fresh_return, fresh) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(fresh_return, SQL_SUCCESS);
    assert_eq!(async_on(&driver, fresh), SQL_SUCCESS);
    assert_eq!(driver.more_results(fresh), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request more_results"), 2);

    // Prepared but not executed is host-local SQL_NO_DATA with no request.
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    let mut prepared = b"select 1\0".to_vec();
    assert_eq!(
        poll_original(|| driver.prepare(fresh, Some(prepared.as_mut_slice()), NTS)),
        SQL_SUCCESS,
        "prepare: {}",
        driver.diagnostics(SQL_HANDLE_STMT, fresh)
    );
    assert_eq!(driver.more_results(fresh), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request more_results"), 2);

    // Cursor closed on an executed batch is host-local SQL_NO_DATA.
    assert_eq!(
        set_stmt_value(&driver, fresh, SQL_ATTR_ASYNC_ENABLE, 0),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, fresh, batch), SQL_SUCCESS);
    assert_eq!(
        set_stmt_value(&driver, fresh, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    assert_eq!(driver.free_stmt(fresh, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(driver.more_results(fresh), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request more_results"), 2);

    // Host-local functions with async ON stay synchronous and send no request.
    assert_eq!(
        set_stmt_value(&driver, fresh, SQL_ATTR_ASYNC_ENABLE, 0),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, fresh, "select n from many_rows"), SQL_SUCCESS);
    assert_eq!(
        set_stmt_value(&driver, fresh, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    assert_eq!(driver.fetch(fresh), SQL_SUCCESS);
    let requests_before = report_count_prefix(&config, "request ");
    let (get_data_rc, value, _) = driver.get_data(fresh, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("1"));
    assert!(driver.describe_col(fresh, 1, 64, false).0 == SQL_SUCCESS);
    assert!(driver.col_attribute_numeric(fresh, 1, SQL_DESC_COUNT).0 == SQL_SUCCESS);
    assert_eq!(driver.num_result_cols(fresh), (SQL_SUCCESS, 1));
    assert_eq!(driver.num_params(fresh), (SQL_ERROR, 0));
    assert_eq!(report_count_prefix(&config, "request "), requests_before);

    // SQLPutData and SQLParamData outside a sequence stay synchronous.
    assert_eq!(driver.put_data(fresh, Some(b"x"), 1), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        fresh,
        "HY010",
        "SQLPutData no sequence",
    );
    let (param_rc, token) = driver.param_data(fresh);
    assert_eq!(param_rc, SQL_ERROR);
    assert_eq!(token, 0);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        fresh,
        "HY010",
        "SQLParamData no sequence",
    );

    // SQLGetTypeInfo and its wide form stay synchronous with async on.
    assert_eq!(driver.free_stmt(fresh, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(driver.get_type_info(fresh, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(driver.free_stmt(fresh, SQL_CLOSE), SQL_SUCCESS);
    // SAFETY: the statement is connected and holds no open cursor.
    assert_eq!(
        unsafe { SQLGetTypeInfoW(fresh, SQL_ALL_TYPES) },
        SQL_SUCCESS
    );

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, fresh), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_fetch_page_async_and_buffered_row_sync() {
    let config = mock();
    config.set_mode("async-hold-fetch");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    // Pre-request error on a statement without a cursor stays synchronous.
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    assert_eq!(driver.fetch(stmt), SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY010", "fetch no cursor");
    assert_eq!(report_count(&config, "request fetch"), 0);

    // Forward-only buffered rows, SQL_NO_DATA, and pre-request errors are
    // synchronous and send no fetch request.
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        exec(
            &driver,
            stmt,
            "select name from customers where customer_id = 1"
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    // SAFETY: the statement is live and holds an open cursor.
    assert_eq!(unsafe { SQLFetchScroll(stmt, 99, 0) }, SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY106",
        "invalid orientation",
    );
    assert_eq!(report_count(&config, "request fetch"), 0);
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);
    assert_eq!(driver.fetch(stmt), SQL_NO_DATA);
    assert_eq!(driver.fetch(stmt), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request fetch"), 0);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // Static cursor: the execute reply buffers the first 500-row rowset, so
    // that fetch is served synchronously; later pages request asynchronously.
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ROW_ARRAY_SIZE, 500),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 0),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, stmt, "select n from many_rows"), SQL_SUCCESS);
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    let fetch_before = report_count(&config, "request fetch");

    // The first rowset (rows 1..=500) is buffered: no request, no async hold.
    assert_eq!(
        driver.fetch(stmt),
        SQL_SUCCESS,
        "buffered first page: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(report_count(&config, "request fetch"), fetch_before);
    assert_eq!(report_count(&config, "async-hold entered fetch"), 0);
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("1"));

    // The second rowset starts at row 501 and requests one page asynchronously.
    assert_eq!(driver.fetch(stmt), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered fetch", 1);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 1);
    assert_eq!(driver.fetch(stmt), SQL_STILL_EXECUTING);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 1);
    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS,
        "second page: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("501"));
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 1);

    // The third rowset starts at row 1001 and requests the last page.
    assert_eq!(driver.fetch(stmt), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered fetch", 2);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 2);
    release(&release_file);
    assert_eq!(
        poll_complete_async(&driver, SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS,
        "third page: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("1001"));
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 2);

    // The fourth rowset starts past row 1250: synchronous SQL_NO_DATA.
    assert_eq!(driver.fetch(stmt), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request fetch"), fetch_before + 2);
    assert_eq!(report_count(&config, "async-hold entered fetch"), 2);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // SQLFetchScroll NEXT over the same static pages: the buffered first rowset
    // is synchronous, later pages are async, and SQL_NO_DATA adds no request.
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 0),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, stmt, "select n from many_rows"), SQL_SUCCESS);
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_ASYNC_ENABLE, 1),
        SQL_SUCCESS
    );
    let scroll_before = report_count(&config, "request fetch");
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
        SQL_SUCCESS,
        "static buffered first rowset: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(report_count(&config, "request fetch"), scroll_before);
    assert_eq!(report_count(&config, "async-hold entered fetch"), 2);
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("1"));

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered fetch", 3);
    assert_eq!(report_count(&config, "request fetch"), scroll_before + 1);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_STILL_EXECUTING);
    assert_eq!(report_count(&config, "request fetch"), scroll_before + 1);
    release(&release_file);
    assert_eq!(
        poll_original(|| fetch_scroll(stmt, SQL_FETCH_NEXT, 0)),
        SQL_SUCCESS,
        "static second rowset: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("501"));
    remove_release(&release_file);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered fetch", 4);
    assert_eq!(report_count(&config, "request fetch"), scroll_before + 2);
    release(&release_file);
    assert_eq!(
        poll_original(|| fetch_scroll(stmt, SQL_FETCH_NEXT, 0)),
        SQL_SUCCESS,
        "static third rowset: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (get_data_rc, value, _) = driver.get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(get_data_rc, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("1001"));
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request fetch"), scroll_before + 2);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_NO_DATA);
    assert_eq!(report_count(&config, "request fetch"), scroll_before + 2);
    assert_eq!(report_count(&config, "async-hold entered fetch"), 4);
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_in_flight_function_gate() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let (second_return, same_conn_stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(second_return, SQL_SUCCESS);

    let (other_dbc_return, other_dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(other_dbc_return, SQL_SUCCESS);
    connect(&driver, other_dbc);
    let (other_stmt_return, other_conn_stmt) = driver.alloc_handle(SQL_HANDLE_STMT, other_dbc);
    assert_eq!(other_stmt_return, SQL_SUCCESS);

    let info_before = report_count(&config, "request get_info");
    let tables_before = report_count(&config, "request get_tables");
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");

    // --- Allowed calls while the operation is in flight.
    let mut code: SQLRETURN = -999;
    assert_eq!(
        driver.complete_async(SQL_HANDLE_STMT, stmt, Some(&mut code)),
        SQL_SUCCESS
    );
    assert_eq!(code, SQL_STILL_EXECUTING);
    assert_eq!(driver.get_diag_field(SQL_HANDLE_STMT, stmt).0, SQL_SUCCESS);
    assert_ne!(driver.get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0, SQL_ERROR);
    let (alloc_return, extra_stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(alloc_return, SQL_SUCCESS);

    let mut env_version: u32 = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: all output cells are live for the call.
    assert_eq!(
        unsafe {
            SQLGetEnvAttr(
                env,
                SQL_ATTR_ODBC_VERSION,
                (&mut env_version as *mut u32).cast(),
                4,
                &mut length,
            )
        },
        SQL_SUCCESS
    );
    let mut connection_dead: u32 = 0;
    // SAFETY: all output cells are live for the call.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                (&mut connection_dead as *mut u32).cast(),
                4,
                &mut length,
            )
        },
        SQL_SUCCESS
    );
    // A forwarded get_attribute needs the occupied data slot: HY010, no
    // request. The host-owned connection attributes stay synchronous.
    let attr_before = report_count(&config, "request get_attribute");
    let mut access_mode: u32 = 0;
    // SAFETY: all output cells are live for the call.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                (&mut access_mode as *mut u32).cast(),
                4,
                &mut length,
            )
        },
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "forwarded get connect attr",
    );
    assert_eq!(report_count(&config, "request get_attribute"), attr_before);
    let mut async_enable: u32 = 99;
    // SAFETY: all output cells are live for the call.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                (&mut async_enable as *mut u32).cast(),
                4,
                &mut length,
            )
        },
        SQL_SUCCESS,
        "host-owned ASYNC_ENABLE stays synchronous"
    );
    assert_eq!(async_enable, 0);

    let (info_rc, value, _) = info_u32(&driver, dbc, SQL_ASYNC_MODE, 4);
    assert_eq!(info_rc, SQL_SUCCESS);
    assert_eq!(value, SQL_AM_STATEMENT);
    let (functions_rc, supported) = driver.get_functions(dbc, SQL_API_SQLEXECDIRECT);
    assert_eq!(functions_rc, SQL_SUCCESS);
    assert_eq!(supported, vec![SQL_TRUE]);
    let mut native_text = b"select 1\0".to_vec();
    let (native_rc, _, _) =
        driver.native_sql(dbc, Some(native_text.as_mut_slice()), NTS, 128, false);
    assert_eq!(native_rc, SQL_SUCCESS);

    // A forwarded get_info needs the occupied data slot: HY010, no request.
    let (dbms_rc, _, _) = driver.get_info(dbc, SQL_DBMS_NAME, 256, false);
    assert_eq!(dbms_rc, SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_DBC, dbc, "HY010", "forwarded get_info");
    assert_eq!(report_count(&config, "request get_info"), info_before);

    // --- Blocked calls on the in-flight statement or its connection.
    assert_eq!(driver.get_data(stmt, 1, SQL_C_CHAR, 16).0, SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "get_data in flight",
    );
    assert_eq!(driver.fetch(same_conn_stmt), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        same_conn_stmt,
        "HY010",
        "fetch same connection",
    );
    assert_eq!(exec(&driver, same_conn_stmt, "select 1"), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        same_conn_stmt,
        "HY010",
        "exec same connection",
    );
    assert_eq!(catalog_call(&driver, same_conn_stmt, "tables"), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        same_conn_stmt,
        "HY010",
        "catalog same connection",
    );
    assert_eq!(report_count(&config, "request get_tables"), tables_before);
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY010", "set stmt attr");
    assert_eq!(
        set_stmt_value(&driver, same_conn_stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_ERROR
    );
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        same_conn_stmt,
        "HY010",
        "set attr same connection",
    );
    let mut max_rows: SQLULEN = 0;
    // SAFETY: all output cells are live for the call.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut max_rows as *mut SQLULEN).cast(),
                0,
                &mut length,
            )
        },
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY010", "get stmt attr");
    assert_eq!(
        set_connect_value(&driver, dbc, SQL_ATTR_CONNECTION_TIMEOUT, 30),
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_DBC, dbc, "HY010", "set connect attr");
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY010", "free stmt close");
    assert_eq!(driver.close_cursor(stmt), SQL_ERROR);
    expect_diag(&driver, SQL_HANDLE_STMT, stmt, "HY010", "close cursor");
    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, stmt), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "free stmt in flight",
    );
    assert_eq!(driver.disconnect(dbc), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "disconnect in flight",
    );
    // SAFETY: the handle and constants are valid.
    assert_eq!(
        unsafe { SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT) },
        SQL_ERROR
    );
    expect_diag(&driver, SQL_HANDLE_DBC, dbc, "HY010", "end tran in flight");

    // --- Another connection is not rejected by the gate.
    assert_eq!(
        set_stmt_value(&driver, other_conn_stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_SUCCESS
    );
    let (other_info, other_value, _) = info_u32(&driver, other_dbc, SQL_ASYNC_MODE, 4);
    assert_eq!(other_info, SQL_SUCCESS);
    assert_eq!(other_value, SQL_AM_STATEMENT);

    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS,
        "original call: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    remove_release(&release_file);

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, extra_stmt), SQL_SUCCESS);
    assert_eq!(
        driver.free_handle(SQL_HANDLE_STMT, same_conn_stmt),
        SQL_SUCCESS
    );
    assert_eq!(
        driver.free_handle(SQL_HANDLE_STMT, other_conn_stmt),
        SQL_SUCCESS
    );
    assert_eq!(driver.disconnect(other_dbc), SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, other_dbc), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn pre_request_validation_never_reads_statement_text() {
    let config = mock();
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    // A page-zero pointer would fault if any pre-request error path
    // dereferenced it.
    let bogus_ansi = 0x10usize as *mut SQLCHAR;
    let bogus_wide = 0x10usize as *mut SQLWCHAR;
    let bogus_handle = 0xDEAD_BEEF_usize as SQLHSTMT;
    let frame_count = |line: &str| report_count(&config, line);
    let statement_requests = || frame_count("request exec_direct") + frame_count("request prepare");
    let requests_before = statement_requests();

    // Invalid handle: all four entrypoints reject before reading the pointer.
    // SAFETY: the handles are bogus/null and the pointers are never read.
    unsafe {
        assert_eq!(
            SQLExecDirect(bogus_handle, bogus_ansi, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLExecDirectW(bogus_handle, bogus_wide, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLPrepare(bogus_handle, bogus_ansi, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLPrepareW(bogus_handle, bogus_wide, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLExecDirect(std::ptr::null_mut(), bogus_ansi, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLPrepare(std::ptr::null_mut(), bogus_ansi, NTS),
            SQL_INVALID_HANDLE
        );
    }
    assert_eq!(
        statement_requests(),
        requests_before,
        "invalid handle sent no statement request"
    );

    // Open cursor: SQLPrepare returns 24000 before reading the text pointer,
    // in both ANSI and wide forms.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_SUCCESS);
    let requests_before = statement_requests();
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLPrepare(stmt, bogus_ansi, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "open cursor prepare ANSI",
    );
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLPrepareW(stmt, bogus_wide, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "open cursor prepare wide",
    );
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // SQL_NEED_DATA: all four entrypoints return HY010 before reading the
    // text pointer.
    assert_eq!(
        driver.bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            10,
            0,
            ParameterValuePointer::Token(7),
            Some(10),
            Some(SQL_DATA_AT_EXEC),
        ),
        SQL_SUCCESS
    );
    assert_eq!(exec(&driver, stmt, "select ?"), SQL_NEED_DATA);
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLExecDirect(stmt, bogus_ansi, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "need-data exec direct ANSI",
    );
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLExecDirectW(stmt, bogus_wide, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "need-data exec direct wide",
    );
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLPrepare(stmt, bogus_ansi, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "need-data prepare ANSI",
    );
    // SAFETY: the handle is live and the pointers are never read.
    unsafe {
        assert_eq!(SQLPrepareW(stmt, bogus_wide, NTS), SQL_ERROR);
    }
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "need-data prepare wide",
    );
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(driver.free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);

    // Disconnected connection: the statement handle is invalidated and the
    // entrypoints return SQL_INVALID_HANDLE without reading the pointer.
    let (second_dbc_return, second_dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(second_dbc_return, SQL_SUCCESS);
    connect(&driver, second_dbc);
    let (second_stmt_return, second_stmt) = driver.alloc_handle(SQL_HANDLE_STMT, second_dbc);
    assert_eq!(second_stmt_return, SQL_SUCCESS);
    assert_eq!(driver.disconnect(second_dbc), SQL_SUCCESS);
    // SAFETY: the disconnected statement handle is stale; the pointers are
    // never read.
    unsafe {
        assert_eq!(
            SQLExecDirect(second_stmt, bogus_ansi, NTS),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            SQLPrepareW(second_stmt, bogus_wide, NTS),
            SQL_INVALID_HANDLE
        );
    }
    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, second_dbc), SQL_SUCCESS);

    assert_eq!(
        statement_requests(),
        requests_before,
        "pre-request validation sent no statement request"
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_cancel_in_flight() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    // Idle cancel is host-local SQL_SUCCESS and sends nothing.
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(report_count(&config, "request cancel"), 0);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered exec_direct", 1);
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(poll_original(|| exec(&driver, stmt, "select 1")), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY008",
        "cancelled async exec",
    );

    // The session remains usable for the next asynchronous statement. The
    // cancelled handler can hold the server's data slot for a moment, so the
    // second exec may complete with HY010 before reaching the mock.
    start_async_exec_after_cancel(&driver, stmt, &config, 2);
    assert_eq!(report_count(&config, "request exec_direct"), 2);
    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS
    );
    remove_release(&release_file);

    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_cancel_without_support() {
    let config = mock();
    config.set_env("MOCK_SIDECAR_WITHHOLD_CANCEL", "1");
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered exec_direct", 1);
    assert_eq!(driver.cancel(stmt), SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "cancel without support",
    );
    assert_eq!(report_count(&config, "request cancel"), 0);

    release(&release_file);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS,
        "uncancelled call: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    remove_release(&release_file);

    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_worker_uses_data_slot() {
    let config = mock();
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let (other_dbc_return, other_dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(other_dbc_return, SQL_SUCCESS);
    connect(&driver, other_dbc);
    let (other_stmt_return, other_stmt) = driver.alloc_handle(SQL_HANDLE_STMT, other_dbc);
    assert_eq!(other_stmt_return, SQL_SUCCESS);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);

    // The held worker request owns the one data slot; a request from another
    // connection queues and writes no frame until the slot frees.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report(&config, "async-hold entered exec_direct");
    assert_eq!(report_count(&config, "request exec_direct"), 1);

    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<SQLRETURN>();
    let other_token = other_stmt as usize;
    let queued = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let other_stmt = other_token as SQLHSTMT;
        let mut text = b"select 1\0".to_vec();
        started_tx.send(()).expect("signal start");
        let return_code = driver.exec_direct(other_stmt, Some(text.as_mut_slice()), NTS);
        done_tx.send(return_code).expect("signal done");
    });
    started_rx.recv().expect("thread started");
    let deadline = Instant::now() + Duration::from_millis(150);
    while Instant::now() < deadline {
        assert_eq!(report_count(&config, "request exec_direct"), 1);
        assert!(
            done_rx.recv_timeout(Duration::from_millis(5)).is_err(),
            "the queued request completed before the slot freed"
        );
    }
    release(&release_file);
    assert_eq!(
        done_rx.recv_timeout(WAIT).expect("queued call done"),
        SQL_SUCCESS
    );
    queued.join().expect("queued thread");
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request exec_direct"), 2);

    // A request still queued for the data slot is tripped in place: the
    // original call returns HY008 without writing a frame.
    assert_eq!(exec(&driver, stmt, "select 1"), SQL_STILL_EXECUTING);
    wait_for_report_count(&config, "async-hold entered exec_direct", 3);
    assert_eq!(report_count(&config, "request exec_direct"), 3);
    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<SQLRETURN>();
    let queued_cancel = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let other_stmt = other_token as SQLHSTMT;
        let mut text = b"select 1\0".to_vec();
        started_tx.send(()).expect("signal start");
        let return_code = driver.exec_direct(other_stmt, Some(text.as_mut_slice()), NTS);
        done_tx.send(return_code).expect("signal done");
    });
    started_rx.recv().expect("thread started");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(report_count(&config, "request exec_direct"), 3);
    assert_eq!(driver.cancel(other_stmt), SQL_SUCCESS);

    // The tripped marker survives until the slot frees: the queued call then
    // returns HY008 without writing a frame, and the holder completes.
    release(&release_file);
    assert_eq!(
        done_rx.recv_timeout(WAIT).expect("queued call done"),
        SQL_ERROR
    );
    queued_cancel.join().expect("queued cancel thread");
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        other_stmt,
        "HY008",
        "queued cancel",
    );
    assert_eq!(report_count(&config, "request exec_direct"), 3);
    assert_eq!(
        poll_original(|| exec(&driver, stmt, "select 1")),
        SQL_SUCCESS
    );
    remove_release(&release_file);
    assert_eq!(report_count(&config, "request exec_direct"), 3);

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, other_stmt), SQL_SUCCESS);
    assert_eq!(driver.disconnect(other_dbc), SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, other_dbc), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn async_synchronous_slice_operations() {
    let config = mock();
    config.set_mode("set-pos");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    // SQLSetPos(SQL_POSITION) is host-local and SQLSetPos(SQL_REFRESH) is a
    // synchronous wire operation even with async on.
    assert_eq!(
        set_stmt_value(&driver, stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        exec(
            &driver,
            stmt,
            "select customer_id from customers order by customer_id"
        ),
        SQL_SUCCESS
    );
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);
    assert_eq!(async_on(&driver, stmt), SQL_SUCCESS);
    let set_pos_before = report_count(&config, "request set_pos");
    // SAFETY: the statement is live and the cursor is positioned on row 1.
    assert_eq!(
        unsafe { SQLSetPos(stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE) },
        SQL_SUCCESS
    );
    assert_eq!(report_count(&config, "request set_pos"), set_pos_before);
    // SAFETY: the statement is live and the rowset is positioned.
    assert_eq!(
        unsafe { SQLSetPos(stmt, 1, SQL_REFRESH, SQL_LOCK_NO_CHANGE) },
        SQL_SUCCESS
    );
    assert_eq!(report_count(&config, "request set_pos"), set_pos_before + 1);
    // SQLBulkOperations stays synchronous; the capability refusal is not STILL.
    // SAFETY: the statement is live with a static cursor.
    assert_eq!(unsafe { SQLBulkOperations(stmt, SQL_ADD) }, SQL_ERROR);
    expect_diag(
        &driver,
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "bulk operations without capability",
    );
    assert_eq!(driver.free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

    // The final SQLParamData executes synchronously even with async on.
    let (second_return, second) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(second_return, SQL_SUCCESS);
    assert_eq!(async_on(&driver, second), SQL_SUCCESS);
    assert_eq!(
        driver.bind_parameter(
            second,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            64,
            0,
            ParameterValuePointer::Token(7),
            Some(64),
            Some(SQL_DATA_AT_EXEC),
        ),
        SQL_SUCCESS
    );
    let exec_before = report_count(&config, "request exec_direct");
    assert_eq!(exec(&driver, second, "select ?"), SQL_NEED_DATA);
    assert_eq!(report_count(&config, "request exec_direct"), exec_before);
    assert_eq!(driver.param_data(second), (SQL_NEED_DATA, 7));
    assert_eq!(driver.put_data(second, Some(b"Alice"), 5), SQL_SUCCESS);
    assert_eq!(
        driver.param_data(second).0,
        SQL_SUCCESS,
        "final param_data: {}",
        driver.diagnostics(SQL_HANDLE_STMT, second)
    );
    assert_eq!(
        report_count(&config, "request exec_direct"),
        exec_before + 1
    );

    assert_eq!(driver.free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);
}
