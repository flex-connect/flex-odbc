// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance for transport liveness and isolation (Phase 10).
//!
//! A SQL Server capture cannot express a hung sidecar, so these scenarios use
//! the in-process TLS `GrpcServer` with a stub that never answers. The host
//! bounds an ODBC attribute of `0` with `TransportMaxCallMs`, and a cancel in
//! one environment must not disturb another environment on the same server.
//! Every wait is bounded by `WAIT` (2 s) or a 2 s elapsed assertion; the file
//! mutates process-global configuration and must run with
//! `--test-threads=1`.

use std::time::{Duration, Instant};

use flex_odbc_test_harness::grpc_conformance::{
    GrpcConfig, GrpcConfigOptions, GrpcServer, Pki, StubCall, StubFactory, WAIT, server_config,
};
use flex_odbc_test_harness::*;

const TOKEN: &str = "transport-runtime-token";

fn options<'a>(ca_pem: &'a str) -> GrpcConfigOptions<'a> {
    GrpcConfigOptions {
        ca_pem,
        token: Some(TOKEN),
        client: None,
    }
}

fn allocate_env(driver: &dyn DriverApi) -> SQLHANDLE {
    let (return_code, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    assert!(!env.is_null());
    env
}

fn allocate_dbc(driver: &dyn DriverApi, env: SQLHANDLE) -> SQLHANDLE {
    let (return_code, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC)");
    assert!(!dbc.is_null());
    dbc
}

fn connect(driver: &dyn DriverApi, dbc: SQLHANDLE) -> SQLRETURN {
    let mut input = b"DSN=transport;\0".to_vec();
    let mut output = [0u8; 128];
    driver.driver_connect(dbc, &mut input, &mut output).0
}

fn allocate_and_connect(driver: &dyn DriverApi) -> (SQLHANDLE, SQLHANDLE) {
    let env = allocate_env(driver);
    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = allocate_dbc(driver, env);
    assert_eq!(
        connect(driver, dbc),
        SQL_SUCCESS,
        "SQLDriverConnect: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    (env, dbc)
}

fn allocate_stmt(driver: &dyn DriverApi, dbc: SQLHANDLE) -> SQLHANDLE {
    let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    assert!(!stmt.is_null());
    stmt
}

fn exec_query(driver: &dyn DriverApi, stmt: SQLHANDLE, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS as SQLINTEGER)
}

fn set_query_timeout(stmt: SQLHANDLE, seconds: isize) {
    // SAFETY: the statement is live and integer attributes pass the value in
    // ValuePtr.
    assert_eq!(
        unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, seconds as SQLPOINTER, 0) },
        SQL_SUCCESS
    );
}

fn set_login_timeout(dbc: SQLHANDLE, seconds: isize) {
    // SAFETY: the connection is live and integer attributes pass the value in
    // ValuePtr.
    assert_eq!(
        unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_LOGIN_TIMEOUT, seconds as SQLPOINTER, 0) },
        SQL_SUCCESS
    );
}

fn free_quietly(driver: &dyn DriverApi, handle_type: SQLSMALLINT, handle: SQLHANDLE) {
    if !handle.is_null() {
        let _ = driver.free_handle(handle_type, handle);
    }
}

/// Poll a worker under a deadline. Returns `false` when it is still running,
/// so a missing backstop reports a failure instead of wedging the binary.
fn wait_finished<T>(handle: &std::thread::JoinHandle<T>, bound: Duration) -> bool {
    let deadline = Instant::now() + bound;
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Join a worker under a deadline, so a regression reports a failure instead
/// of wedging the test binary.
fn join_bounded<T>(handle: std::thread::JoinHandle<T>, what: &str) -> T {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "{what} did not finish within 2 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    handle.join().expect(what)
}

#[test]
fn an_unbounded_query_timeout_is_bounded_by_the_transport_backstop() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::ExecDirect);
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set("TransportMaxCallMs", "500");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    set_query_timeout(stmt, 0);

    let stmt_token = stmt as usize;
    let started = Instant::now();
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        exec_query(&driver, stmt_token as SQLHANDLE, "select 1")
    });
    if !wait_finished(&thread, WAIT) {
        block.release();
        drop(thread.join());
        panic!("an ODBC query timeout of 0 is not bounded by the transport backstop");
    }
    let return_code = thread.join().expect("the execute worker");
    assert!(
        started.elapsed() < WAIT,
        "the 500 ms backstop bounds an ODBC timeout of 0"
    );
    assert_eq!(return_code, SQL_ERROR, "the backstop fails the execute");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "backstop timeout");
    let diagnostics = driver.diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        diagnostics.contains("500"),
        "the diagnostic names the configured backstop: {diagnostics}"
    );

    block.release();
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "the session stays usable after the backstop: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn an_unbounded_login_timeout_is_bounded_by_the_transport_backstop() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::Connect);
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set("TransportMaxCallMs", "500");

    let driver = LibraryDriver::default();
    let env = allocate_env(&driver);
    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = allocate_dbc(&driver, env);
    set_login_timeout(dbc, 0);

    let dbc_token = dbc as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        connect(&driver, dbc_token as SQLHANDLE)
    });
    block.wait_started();

    let started = Instant::now();
    if !wait_finished(&thread, WAIT) {
        block.release();
        drop(thread.join());
        panic!("an ODBC login timeout of 0 is not bounded by the transport backstop");
    }
    let return_code = thread.join().expect("the connect worker");
    assert!(
        started.elapsed() < WAIT,
        "the 500 ms backstop bounds an ODBC login timeout of 0"
    );
    assert_eq!(return_code, SQL_ERROR, "the backstop fails the connect");
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYT00", "backstop connect");
    let diagnostics = driver.diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        diagnostics.contains("500"),
        "the diagnostic names the configured backstop: {diagnostics}"
    );

    block.release();
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn a_cancel_in_one_environment_does_not_affect_another() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::ExecDirect);
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));

    let driver = LibraryDriver::default();
    let (env_a, dbc_a) = allocate_and_connect(&driver);
    let stmt_a = allocate_stmt(&driver, dbc_a);
    let (env_b, dbc_b) = allocate_and_connect(&driver);
    let stmt_b = allocate_stmt(&driver, dbc_b);

    let stmt_a_token = stmt_a as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        exec_query(&driver, stmt_a_token as SQLHANDLE, "select 1")
    });
    block.wait_started();

    // Environment B is a separate channel; A's held request must not block it.
    let started = Instant::now();
    assert_eq!(
        exec_query(&driver, stmt_b, "select 2"),
        SQL_SUCCESS,
        "B executes while A is in flight: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt_b)
    );
    assert!(
        started.elapsed() < WAIT,
        "B is not serialized behind A's environment"
    );

    assert_eq!(
        driver.cancel(stmt_a),
        SQL_SUCCESS,
        "A's statement cancel is acknowledged"
    );
    let return_code = join_bounded(thread, "A's execute worker");
    assert_eq!(return_code, SQL_ERROR, "the cancelled execute fails");
    expect_sqlstate(SQL_HANDLE_STMT, stmt_a, "HY008", "cancelled execute");

    block.release();
    free_quietly(&driver, SQL_HANDLE_STMT, stmt_a);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc_a);
    free_quietly(&driver, SQL_HANDLE_ENV, env_a);
    free_quietly(&driver, SQL_HANDLE_STMT, stmt_b);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc_b);
    free_quietly(&driver, SQL_HANDLE_ENV, env_b);
}
