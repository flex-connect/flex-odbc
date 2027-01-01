// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: statement-level cancellation (Phase 7).
//!
//! `SQLCancel` and `SQLCancelHandle(SQL_HANDLE_STMT, ...)` share one path: a
//! matching in-flight statement request is sent to the sidecar, the server SDK
//! answers the cancelled call with `HY008`, and the session stays usable. The
//! mock holds the target operation (its `cancel-*` modes) and its request
//! report synchronizes the tests on that operation. The server SDK intercepts
//! the cancel before the mock handler, so the report cannot prove that no
//! cancel frame was written; the no-frame assertions live in the sidecar and
//! session unit tests.
//!
//! These tests mutate the process-global environment, so run them with
//! `--test-threads=1`.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flex_odbc::odbc::auth::{ScriptedBrowser, install_scripted_browser, take_scripted_browser};
use flex_odbc::odbc::convert::types::SQL_C_CHAR;
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
// A failure ceiling, not a latency expectation: a loaded CI runner can stall a
// freshly spawned mock child or its report write for more than ten seconds.
const WAIT: Duration = Duration::from_secs(60);
const NORMAL_QUERY: &str = "select customer_id from customers order by customer_id";

fn mock() -> SidecarConfig {
    SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))
}

fn connect(driver: &dyn DriverApi, dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver.driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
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

/// Re-run `select 1` after a cancel. The server keeps the data slot busy until
/// the cancelled handler really returns, so the first attempt may answer
/// `HY010`; retry within a bounded window and return the first other result.
fn exec_after_cancel(driver: &dyn DriverApi, stmt: SQLHSTMT) -> SQLRETURN {
    let deadline = Instant::now() + WAIT;
    loop {
        let returned = exec(driver, stmt, "select 1");
        if returned != SQL_ERROR
            || !driver
                .diagnostics(SQL_HANDLE_STMT, stmt)
                .starts_with("HY010")
            || Instant::now() >= deadline
        {
            return returned;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn prepare(driver: &dyn DriverApi, stmt: SQLHSTMT, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.prepare(stmt, Some(text.as_mut_slice()), NTS)
}

/// Whether `report` contains `line` as a complete, newline-terminated line.
///
/// A report append is matched only after its terminating newline is in the
/// file, so a partial or in-progress write is never accepted as the line.
fn report_contains_complete_line(report: &str, line: &str) -> bool {
    report.split_inclusive('\n').any(|entry| {
        entry
            .strip_suffix("\r\n")
            .or_else(|| entry.strip_suffix('\n'))
            == Some(line)
    })
}

/// Wait (bounded) until the mock's report contains `line`.
fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if report_contains_complete_line(&config.reported(), line) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "the mock never reported {line:?}; report:\n{}",
        config.reported()
    );
}

#[test]
fn wait_for_report_matches_only_newline_terminated_lines() {
    assert!(!report_contains_complete_line(
        "request exec_direct",
        "request exec_direct"
    ));
    assert!(!report_contains_complete_line(
        "request connect\npartial requ",
        "partial requ"
    ));
    assert!(report_contains_complete_line(
        "request exec_direct\n",
        "request exec_direct"
    ));
    assert!(report_contains_complete_line(
        "request connect\nrequest exec_direct\n",
        "request exec_direct"
    ));
    assert!(report_contains_complete_line(
        "request exec_direct\r\n",
        "request exec_direct"
    ));
}

/// Run one blocked `exec_direct`, cancel it with `cancel_handle` or `cancel`,
/// and assert the original reports `HY008` and the session survives.
fn cancelled_exec_direct(config: &SidecarConfig, use_cancel_handle: bool) {
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    let text = NORMAL_QUERY.as_bytes().to_vec();
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let mut text = text;
        let stmt = stmt_token as SQLHSTMT;
        driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
    });
    wait_for_report(config, "request exec_direct");
    let cancel_return = if use_cancel_handle {
        driver.cancel_handle(SQL_HANDLE_STMT, stmt)
    } else {
        driver.cancel(stmt)
    };
    assert_eq!(cancel_return, SQL_SUCCESS, "the cancel is acknowledged");
    assert_eq!(
        thread.join().expect("the exec_direct thread finishes"),
        SQL_ERROR,
        "the cancelled exec_direct fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled exec_direct");

    assert_eq!(
        exec_after_cancel(&driver, stmt),
        SQL_SUCCESS,
        "the session survives: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn cancel_during_exec_direct() {
    let config = mock();
    config.set_mode("cancel-exec-direct");
    cancelled_exec_direct(&config, true);
}

#[test]
fn cancel_during_execute() {
    let config = mock();
    config.set_mode("cancel-execute");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(
        prepare(&driver, stmt, NORMAL_QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let stmt = stmt_token as SQLHSTMT;
        driver.execute(stmt)
    });
    wait_for_report(&config, "request execute");
    assert_eq!(
        driver.cancel(stmt),
        SQL_SUCCESS,
        "the cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the execute thread finishes"),
        SQL_ERROR,
        "the cancelled execute fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled execute");

    assert_eq!(
        exec_after_cancel(&driver, stmt),
        SQL_SUCCESS,
        "the session survives: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn cancel_during_fetch() {
    let config = mock();
    config.set_mode("cancel-fetch");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(
        exec(&driver, stmt, NORMAL_QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The first page buffers one row; the second fetch crosses the wire and
    // blocks in the mock until the cancel arrives.
    assert_eq!(
        driver.fetch(stmt),
        SQL_SUCCESS,
        "the buffered row is returned without a request"
    );

    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let stmt = stmt_token as SQLHSTMT;
        driver.fetch(stmt)
    });
    wait_for_report(&config, "request fetch");
    assert_eq!(
        driver.cancel(stmt),
        SQL_SUCCESS,
        "the cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the fetch thread finishes"),
        SQL_ERROR,
        "the cancelled fetch fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled fetch");

    assert_eq!(
        exec_after_cancel(&driver, stmt),
        SQL_SUCCESS,
        "the session survives: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn mock_scan_mode_observes_the_sdk_token_and_the_session_survives() {
    let config = mock();
    config.set_mode("cancel-scan");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    let text = NORMAL_QUERY.as_bytes().to_vec();
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let stmt = stmt_token as SQLHSTMT;
        let mut text = text;
        driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
    });
    wait_for_report(&config, "cancel-scan started");
    assert_eq!(
        driver.cancel(stmt),
        SQL_SUCCESS,
        "the cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the scan thread finishes"),
        SQL_ERROR,
        "the cancelled scan fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled scan");
    wait_for_report(&config, "cancel-scan stopped");

    assert_eq!(
        exec(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "the session survives: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn cancel_and_cancel_handle_share_the_statement_path() {
    let cancel = mock();
    cancel.set_mode("cancel-exec-direct");
    cancelled_exec_direct(&cancel, false);

    let cancel_handle = mock();
    cancel_handle.set_mode("cancel-exec-direct");
    cancelled_exec_direct(&cancel_handle, true);
}

#[test]
fn the_original_call_reports_hy008_and_the_statement_diagnostics_carry_it() {
    let config = mock();
    config.set_mode("cancel-exec-direct");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);

    let text = NORMAL_QUERY.as_bytes().to_vec();
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let mut text = text;
        let stmt = stmt_token as SQLHSTMT;
        driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
    });
    wait_for_report(&config, "request exec_direct");
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(thread.join().expect("the exec thread finishes"), SQL_ERROR);

    let diagnostic = driver.diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        diagnostic.starts_with("HY008"),
        "the statement carries HY008: {diagnostic}"
    );
    assert_eq!(
        exec_after_cancel(&driver, stmt),
        SQL_SUCCESS,
        "the connection and statement remain usable"
    );
    assert_eq!(
        driver.get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
        SQL_NO_DATA,
        "the successful call clears the statement diagnostics"
    );
    free_all(&driver, env, dbc, stmt);
}

#[test]
fn idle_or_non_matching_cancel_is_success_with_no_frame() {
    // Idle: a valid statement with no operation in flight.
    let _config = mock();
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(driver.cancel(stmt), SQL_SUCCESS);
    assert_eq!(driver.cancel_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_all(&driver, env, dbc, stmt);

    // Non-matching: another statement has the in-flight operation.
    let config = mock();
    config.set_mode("cancel-exec-direct");
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    let (other_return, other) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(other_return, SQL_SUCCESS);

    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let stmt = stmt_token as SQLHSTMT;
        let mut text = NORMAL_QUERY.as_bytes().to_vec();
        text.push(0);
        driver.exec_direct(stmt, Some(text.as_mut_slice()), NTS)
    });
    wait_for_report(&config, "request exec_direct");
    assert_eq!(
        driver.cancel(other),
        SQL_SUCCESS,
        "a non-matching statement cancel is advisory success"
    );
    assert_eq!(
        thread.join().expect("the exec_direct thread finishes"),
        SQL_SUCCESS,
        "the original operation is unaffected"
    );
    assert_eq!(
        driver.fetch(stmt),
        SQL_SUCCESS,
        "the buffered first page is fetchable"
    );

    free_all(&driver, env, dbc, stmt);
    let _ = driver.free_handle(SQL_HANDLE_STMT, other);
}

#[test]
fn a_finished_operation_is_not_cancelled() {
    let _config = mock();
    let driver = LibraryDriver::default();
    let (env, dbc, stmt) = allocate(&driver);
    assert_eq!(
        exec(&driver, stmt, NORMAL_QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        driver.cancel(stmt),
        SQL_SUCCESS,
        "a cancel after completion is advisory success"
    );
    assert_eq!(
        driver.fetch(stmt),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, indicator, bytes) = driver.get_data_bytes(stmt, 1, SQL_C_CHAR, 64, false);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_ne!(indicator, SQL_NULL_DATA);
    assert!(!bytes.is_empty());
    free_all(&driver, env, dbc, stmt);
}

/// Clears the process-global browser seam before and after a test.
struct BrowserSeam;

impl Drop for BrowserSeam {
    fn drop(&mut self) {
        let _ = take_scripted_browser();
    }
}

fn begin_browser_seam() -> BrowserSeam {
    let _ = take_scripted_browser();
    BrowserSeam
}

/// Wait (bounded) until the scripted browser records a launch.
fn wait_for_launch(browser: &Arc<ScriptedBrowser>) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if !browser.launched().is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the browser was never launched; the consent wait was not entered");
}

/// An explicit authorization-code configuration with a long interactive
/// timeout, so only a cancel can end the consent wait within the bound.
fn authorization_code(unique: &str) -> String {
    format!("OAuth2ClientSecret=client-secret-{unique}")
}

/// The sidecar provider for the authorization-code flow with a long
/// interactive bound.
fn install_provider(config: &SidecarConfig, unique: &str) {
    config.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
        &format!("https://authorize-{unique}.invalid/authorize"),
    );
    config.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{unique}.invalid/token"),
    );
    config.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    config.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{unique}"),
    );
    config.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    config.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "30000");
}

/// `SQLDriverConnect` with `SQL_DRIVER_COMPLETE`; a prompting mode needs a
/// non-null window handle.
fn complete_connect(dbc: SQLHDBC, text: &str) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 4096];
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the input is NUL-terminated, the output is writable for its
    // length, and the window handle is an opaque non-null value.
    unsafe {
        SQLDriverConnect(
            dbc,
            1234 as SQLHWND,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    }
}

#[test]
fn connection_cancel_interrupts_an_in_flight_connect() {
    let config = mock();
    config.set_mode("cancel-hang");
    let driver = LibraryDriver::default();
    let (env_return, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(env_return, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    let (dbc_return, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(dbc_return, SQL_SUCCESS, "SQLAllocHandle(DBC)");

    let dbc_token = dbc as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        let dbc = dbc_token as SQLHDBC;
        let mut input = b"DSN=mock;\0".to_vec();
        let mut out = [0u8; 128];
        driver.driver_connect(dbc, &mut input, &mut out).0
    });
    wait_for_report(&config, "request connect");
    assert_eq!(
        driver.cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the connect thread finishes"),
        SQL_ERROR,
        "the cancelled connect fails"
    );
    let diagnostic = driver.diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        diagnostic.starts_with("HY008"),
        "the connection carries HY008: {diagnostic}"
    );

    // The DBC stayed allocated and was not left connected: freeing it succeeds.
    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn connection_cancel_before_connect_request_never_sends_connect() {
    let _seams = begin_browser_seam();
    let config = mock();
    config.set_mode("auth-both");
    install_provider(&config, "a-cancel");
    let browser = install_scripted_browser(ScriptedBrowser::silent());

    let driver = LibraryDriver::default();
    let (env_return, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(env_return, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    let (dbc_return, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(dbc_return, SQL_SUCCESS, "SQLAllocHandle(DBC)");

    let text = authorization_code("a-cancel");
    let dbc_token = dbc as usize;
    let (sender, receiver) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let dbc = dbc_token as SQLHDBC;
        let result = complete_connect(dbc, &text);
        sender.send(result).unwrap_or(());
    });

    wait_for_launch(&browser);
    let started = Instant::now();
    assert_eq!(
        driver.cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the cancel is acknowledged"
    );
    let return_code = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("the cancel wakes the host-side consent wait within 2 s");
    let elapsed = started.elapsed();
    assert_eq!(return_code, SQL_ERROR, "the cancelled connect fails");
    assert!(
        elapsed < Duration::from_secs(2),
        "the connect must return within 2 s, took {elapsed:?}"
    );
    thread.join().expect("the connect thread finishes");
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY008",
        "cancelled connect during the consent wait",
    );

    let report = config.reported();
    assert!(
        !report.lines().any(|line| line == "request connect"),
        "the host-side cancel must send no connect request: {report}"
    );

    assert_eq!(driver.free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
