//! Host-driven idle close and transparent channel reuse (Phase 7; issue #22).
//!
//! These scenarios drive the real linked SDK against an in-process gRPC
//! listener. The listener's own idle close is disabled (`Duration::ZERO`), so a
//! channel that disappears was closed by the host. Every test installs a
//! process-global `GrpcConfig`; run with `--test-threads=1`.

#![allow(clippy::too_many_lines)]

use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::grpc_conformance::{
    BlockControl, GrpcConfig, GrpcConfigOptions, GrpcServer, Pki, StubCall, StubFactory, WAIT,
    server_config, start_csv_server, wait_for_live,
};
use flex_odbc_test_harness::{
    DriverApi, LibraryDriver, SQL_ATTR_ODBC_VERSION, SQL_C_CHAR, SQL_ERROR, SQL_HANDLE_DBC,
    SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3, SQL_SUCCESS, SQLHANDLE,
    expect_sqlstate,
};

const TOKEN: &str = "idle-reuse-token";

/// The driver-key value under test; read at `SQLAllocHandle(ENV)`.
const IDLE_TIMEOUT: &str = "TransportIdleTimeoutMs";

/// The query the CSV starter answers with its full fixture row set.
const QUERY: &str = flex_odbc_rust_sample::CUSTOMER_TYPES_SQL;

fn options(ca_pem: &str) -> GrpcConfigOptions<'_> {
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

fn connect(driver: &dyn DriverApi, dbc: SQLHANDLE) -> flex_odbc_test_harness::SQLRETURN {
    let mut input = b"DSN=grpc;\0".to_vec();
    let mut output = [0u8; 128];
    driver.driver_connect(dbc, &mut input, &mut output).0
}

fn allocate_connected(driver: &dyn DriverApi) -> (SQLHANDLE, SQLHANDLE) {
    let env = allocate_env(driver);
    assert_eq!(
        driver.set_env_attr(
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as flex_odbc_test_harness::SQLLEN
        ),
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

fn exec_query(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    sql: &str,
) -> flex_odbc_test_harness::SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.exec_direct(
        stmt,
        Some(text.as_mut_slice()),
        SQL_NTS as flex_odbc_test_harness::SQLINTEGER,
    )
}

fn free_quietly(
    driver: &dyn DriverApi,
    handle_type: flex_odbc_test_harness::SQLSMALLINT,
    handle: SQLHANDLE,
) {
    if !handle.is_null() {
        let _ = driver.free_handle(handle_type, handle);
    }
}

/// Assert the server keeps `expected` live channels for `duration`; a close
/// inside the window fails the test.
fn stays_live(server: &GrpcServer, expected: usize, duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        assert_eq!(
            server.live_connections(),
            expected,
            "the channel should stay live for {duration:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn idle_close_reopens_on_the_next_connect() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "100");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_connected(&driver);
    assert_eq!(server.live_connections(), 1);

    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    // The environment and connection handles stay valid after the channel is
    // closed underneath them (SQLDisconnect leaves the connection handle valid).
    wait_for_live(&server, 0);

    assert_eq!(
        connect(&driver, dbc),
        SQL_SUCCESS,
        "reconnect after an idle close: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    wait_for_live(&server, 1);

    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = driver.get_data_bytes(stmt, 1, SQL_C_CHAR, 64, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetData");
    assert_ne!(indicator, SQL_NULL_DATA);
    assert!(!bytes.is_empty());

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(config);
}

#[test]
fn connected_handle_prevents_the_idle_close() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "50");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_connected(&driver);
    wait_for_live(&server, 1);
    stays_live(&server, 1, Duration::from_millis(300));

    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    wait_for_live(&server, 0);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(config);
}

#[test]
fn zero_idle_timeout_disables_the_close() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "0");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_connected(&driver);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    stays_live(&server, 1, Duration::from_millis(300));

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    wait_for_live(&server, 0);

    // Control: the same setup with a non-zero timeout does idle-close.
    config.set(IDLE_TIMEOUT, "50");
    let (control_env, control_dbc) = allocate_connected(&driver);
    assert_eq!(driver.disconnect(control_dbc), SQL_SUCCESS);
    wait_for_live(&server, 0);
    free_quietly(&driver, SQL_HANDLE_DBC, control_dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, control_env), SQL_SUCCESS);
    drop(config);
}

#[test]
fn in_flight_request_prevents_the_idle_close() {
    let pki = Pki::generate();
    let (stub, block): (StubFactory, BlockControl) =
        StubFactory::block_until_released(StubCall::ExecDirect);
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "50");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_connected(&driver);
    let stmt = allocate_stmt(&driver, dbc);

    let (result_tx, result_rx) = std::sync::mpsc::channel();
    let driver_ref: &LibraryDriver = &driver;
    // Raw handles are not `Send`; carry the token across the scope boundary.
    let stmt_addr = stmt as usize;
    std::thread::scope(|scope| {
        // Own the control inside the scope so a failed assertion drops it and
        // releases the blocked handler before the scope joins.
        let mut block = block;
        scope.spawn(move || {
            let stmt = stmt_addr as SQLHANDLE;
            result_tx
                .send(exec_query(driver_ref, stmt, "select 1"))
                .unwrap_or(());
        });

        block.wait_started();
        stays_live(&server, 1, Duration::from_millis(250));
        assert!(
            matches!(result_rx.try_recv(), Err(TryRecvError::Empty)),
            "the in-flight call must not return while it is blocked"
        );
        block.release();

        let return_code = result_rx
            .recv_timeout(WAIT)
            .expect("the blocked call returns after release");
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
    });

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    wait_for_live(&server, 0);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(config);
}

#[test]
fn reconnect_racing_an_idle_close_loses_nothing() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "25");

    let driver = LibraryDriver::default();
    let env = allocate_env(&driver);
    assert_eq!(
        driver.set_env_attr(
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as flex_odbc_test_harness::SQLLEN
        ),
        SQL_SUCCESS
    );
    let dbc = allocate_dbc(&driver, env);

    let mut observed_close = false;
    for cycle in 0..20 {
        assert_eq!(
            connect(&driver, dbc),
            SQL_SUCCESS,
            "cycle {cycle} connect: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(
            exec_query(&driver, stmt, QUERY),
            SQL_SUCCESS,
            "cycle {cycle} exec: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(driver.fetch(stmt), SQL_SUCCESS, "cycle {cycle} fetch");
        let (return_code, indicator, _) = driver.get_data_bytes(stmt, 1, SQL_C_CHAR, 64, false);
        assert_eq!(return_code, SQL_SUCCESS, "cycle {cycle} SQLGetData");
        assert_ne!(indicator, SQL_NULL_DATA, "cycle {cycle} row");
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);
        assert_eq!(
            driver.disconnect(dbc),
            SQL_SUCCESS,
            "cycle {cycle} disconnect"
        );
        if cycle == 0 {
            // Deterministic close: prove the idle close is reachable so the
            // immediate-reconnect cycles race a real close.
            wait_for_live(&server, 0);
            observed_close = true;
        } else if server.live_connections() == 0 {
            observed_close = true;
        }
    }
    assert!(
        observed_close,
        "at least one cycle must observe the idle close"
    );

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(config);
}

#[test]
fn free_env_after_an_idle_close_succeeds() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));
    config.set(IDLE_TIMEOUT, "50");

    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_connected(&driver);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    wait_for_live(&server, 0);

    let started = Instant::now();
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    assert!(
        started.elapsed() < WAIT,
        "free_env after an idle close must not block"
    );
    drop(config);
}

#[test]
fn invalid_idle_timeout_is_im001() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert));

    let driver = LibraryDriver::default();
    for value in ["not-a-number", "-1", "999999999999999999999999"] {
        config.set(IDLE_TIMEOUT, value);
        let env = allocate_env(&driver);
        assert_eq!(
            driver.set_env_attr(
                env,
                SQL_ATTR_ODBC_VERSION,
                SQL_OV_ODBC3 as flex_odbc_test_harness::SQLLEN
            ),
            SQL_SUCCESS
        );
        let dbc = allocate_dbc(&driver, env);
        let mut dsn = b"grpc\0".to_vec();
        assert_eq!(
            driver.connect(dbc, &mut dsn, None, None),
            SQL_ERROR,
            "idle timeout {value:?} is unusable configuration"
        );
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "IM001",
            "present-but-unusable idle timeout",
        );
        assert_eq!(
            server.live_connections(),
            0,
            "an unusable configuration opens no channel"
        );
        free_quietly(&driver, SQL_HANDLE_DBC, dbc);
        assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
    drop(config);
}
