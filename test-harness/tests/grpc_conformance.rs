//! End-to-end gRPC conformance (Phase 7; ADR 0007, ADR 0008).
//!
//! These scenarios need a real loopback listener, minted TLS material, and a
//! per-channel CSV session. Every test installs a `GrpcConfig` that mutates
//! process-global environment variables; the file must run with
//! `--test-threads=1`.

use std::process::Command;
use std::time::{Duration, Instant};

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{
    AllocConnectRequest, AllocEnvRequest, ConnectRequest, DisconnectRequest, ExecDirectRequest,
    FreeEnvRequest, HelloRequest, OAuth2Auth, RefreshAuthRequest, Request, Response, request,
    response,
};
use flex_odbc_test_harness::grpc_conformance::{
    GrpcConfig, GrpcConfigOptions, Pki, StubCall, StubFactory, WAIT, start_csv_server,
    wait_for_live,
};
use flex_odbc_test_harness::{
    DriverApi, LibraryDriver, SQL_ATTR_LOGIN_TIMEOUT, SQL_ATTR_ODBC_VERSION,
    SQL_ATTR_QUERY_TIMEOUT, SQL_C_CHAR, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3, SQL_SUCCESS, SQLSetConnectAttr, SQLSetStmtAttr,
    function_baseline_replay, function_baselines, query_baseline_replay, query_baselines,
};

const TOKEN: &str = "matrix-token";

fn options<'a>(ca_pem: &'a str, token: Option<&'a str>) -> GrpcConfigOptions<'a> {
    GrpcConfigOptions {
        ca_pem,
        token,
        client: None,
    }
}

fn driver() -> LibraryDriver {
    LibraryDriver::default()
}

fn allocate_env(driver: &dyn DriverApi) -> flex_odbc_test_harness::SQLHANDLE {
    let (return_code, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(ENV)");
    assert!(!env.is_null());
    env
}

fn allocate_dbc(
    driver: &dyn DriverApi,
    env: flex_odbc_test_harness::SQLHANDLE,
) -> flex_odbc_test_harness::SQLHANDLE {
    let (return_code, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC)");
    assert!(!dbc.is_null());
    dbc
}

fn connect(
    driver: &dyn DriverApi,
    dbc: flex_odbc_test_harness::SQLHANDLE,
) -> flex_odbc_test_harness::SQLRETURN {
    let mut input = b"DSN=grpc;\0".to_vec();
    let mut output = [0u8; 128];
    driver.driver_connect(dbc, &mut input, &mut output).0
}

fn allocate_and_connect(
    driver: &dyn DriverApi,
) -> (
    flex_odbc_test_harness::SQLHANDLE,
    flex_odbc_test_harness::SQLHANDLE,
) {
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

fn allocate_stmt(
    driver: &dyn DriverApi,
    dbc: flex_odbc_test_harness::SQLHANDLE,
) -> flex_odbc_test_harness::SQLHANDLE {
    let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    assert!(!stmt.is_null());
    stmt
}

fn exec_query(
    driver: &dyn DriverApi,
    stmt: flex_odbc_test_harness::SQLHANDLE,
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

fn prepare(
    driver: &dyn DriverApi,
    stmt: flex_odbc_test_harness::SQLHANDLE,
    sql: &str,
) -> flex_odbc_test_harness::SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.prepare(
        stmt,
        Some(text.as_mut_slice()),
        SQL_NTS as flex_odbc_test_harness::SQLINTEGER,
    )
}

fn set_query_timeout(stmt: flex_odbc_test_harness::SQLHANDLE, seconds: isize) {
    // SAFETY: the statement is live and integer attributes pass the value in
    // ValuePtr.
    assert_eq!(
        unsafe {
            SQLSetStmtAttr(
                stmt,
                SQL_ATTR_QUERY_TIMEOUT,
                seconds as flex_odbc_test_harness::SQLPOINTER,
                0,
            )
        },
        SQL_SUCCESS
    );
}

fn set_login_timeout(dbc: flex_odbc_test_harness::SQLHANDLE, seconds: isize) {
    // SAFETY: the connection is live and integer attributes pass the value in
    // ValuePtr.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_LOGIN_TIMEOUT,
                seconds as flex_odbc_test_harness::SQLPOINTER,
                0,
            )
        },
        SQL_SUCCESS
    );
}

fn free_quietly(
    driver: &dyn DriverApi,
    handle_type: flex_odbc_test_harness::SQLSMALLINT,
    handle: flex_odbc_test_harness::SQLHANDLE,
) {
    if !handle.is_null() {
        let _ = driver.free_handle(handle_type, handle);
    }
}

#[test]
fn grpc_lifecycle_and_free_env_close() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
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
    assert_eq!(
        connect(&driver, dbc),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(
            &driver,
            stmt,
            "select customer_id from customers order by customer_id"
        ),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = driver.get_data_bytes(stmt, 1, SQL_C_CHAR, 64, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetData");
    assert_ne!(indicator, SQL_NULL_DATA);
    assert!(!bytes.is_empty());

    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    wait_for_live(&server, 0);
    drop(config);
}

#[test]
fn grpc_query_tier_matches_the_captured_baselines() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let cases = query_baselines::query_cases().expect("query baselines load");
    let outcomes = query_baseline_replay::run_query_cases(&driver, &cases);
    let failures: Vec<_> = outcomes
        .iter()
        .filter_map(|outcome| {
            outcome
                .result
                .as_ref()
                .err()
                .map(|error| format!("{}: {error}", outcome.name))
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(outcomes.len(), cases.len());
}

#[test]
fn grpc_function_replay_runs_against_the_server() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let document = function_baselines::load(&function_baselines::baselines_path())
        .expect("function baselines load");
    let summary = function_baseline_replay::replay_document(&driver, &document);
    assert!(
        summary.failed.is_empty(),
        "replay failures: {:#?}",
        summary.failed
    );
}

#[test]
fn wrong_token_is_an_establish_failure_with_08001() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some("server-token"), None);
    let _config = GrpcConfig::new(
        server.local_addr(),
        options(&pki.server_cert, Some("client-token")),
    );

    let driver = driver();
    let env = allocate_env(&driver);
    wait_for_live(&server, 0);

    let dbc = allocate_dbc(&driver, env);
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "wrong token");
    wait_for_live(&server, 0);

    let started = Instant::now();
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "wrong token retry");
    assert!(
        started.elapsed() < WAIT,
        "a host-only environment retries without I/O"
    );

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn missing_credential_is_im001() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: None,
            client: None,
        },
    );

    let driver = driver();
    let env = allocate_env(&driver);
    let dbc = allocate_dbc(&driver, env);
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "missing loopback credential",
    );
    wait_for_live(&server, 0);

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn mutual_tls_requires_a_client_certificate() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, None, Some(&pki.client_cert));

    // A token satisfies local loopback validation, but the server requires a
    // client certificate, so the TLS handshake is an establish failure.
    let without_cert = GrpcConfig::new(
        server.local_addr(),
        options(&pki.server_cert, Some("unused-token")),
    );
    let driver = driver();
    let env = allocate_env(&driver);
    let dbc = allocate_dbc(&driver, env);
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "mutual TLS without a client certificate",
    );
    wait_for_live(&server, 0);

    let started = Instant::now();
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "mutual TLS without a client certificate retry",
    );
    assert!(
        started.elapsed() < WAIT,
        "a host-only environment retries without I/O"
    );

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(without_cert);

    let with_cert = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: None,
            client: Some((&pki.client_cert, &pki.client_key)),
        },
    );
    let env = allocate_env(&driver);
    let dbc = allocate_dbc(&driver, env);
    assert_eq!(
        connect(&driver, dbc),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(server.live_connections(), 1);
    assert_eq!(driver.disconnect(dbc), SQL_SUCCESS);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    wait_for_live(&server, 0);
    drop(with_cert);
}

#[test]
fn mutual_tls_rejects_an_untrusted_client_certificate() {
    let pki = Pki::generate();
    let untrusted = Pki::generate();
    let server = start_csv_server(&pki, None, Some(&pki.client_cert));

    let untrusted_identity = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: None,
            client: Some((&untrusted.client_cert, &untrusted.client_key)),
        },
    );
    let driver = driver();
    let env = allocate_env(&driver);
    let dbc = allocate_dbc(&driver, env);
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "mutual TLS with an untrusted client certificate",
    );
    wait_for_live(&server, 0);

    let started = Instant::now();
    assert_eq!(connect(&driver, dbc), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "untrusted client certificate retry",
    );
    assert!(
        started.elapsed() < WAIT,
        "a host-only environment retries without I/O"
    );

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(untrusted_identity);
}

#[test]
fn malformed_reply_is_a_transport_failure_and_kills_the_session() {
    let pki = Pki::generate();
    let stub = StubFactory::mismatched_request_id(StubCall::ExecDirect);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "echo-mismatched reply",
    );

    let started = Instant::now();
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "call after the malformed reply",
    );
    assert!(
        started.elapsed() < WAIT,
        "the dead session fails fast instead of waiting for another reply"
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn oversize_reply_is_rejected_without_allocation_panic() {
    let pki = Pki::generate();
    let stub = StubFactory::oversize_reply(StubCall::ExecDirect);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "08S01", "oversize reply");

    let started = Instant::now();
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "call after the oversize reply",
    );
    assert!(started.elapsed() < WAIT, "the dead session fails fast");

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn per_request_timeout_keeps_the_session_alive() {
    let pki = Pki::generate();
    let (stub, delay) = StubFactory::delay_first(StubCall::ExecDirect, Duration::from_millis(1600));
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    set_query_timeout(stmt, 1);
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "delayed exec_direct");
    assert_eq!(server.live_connections(), 1, "the channel stays open");

    delay.wait();
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(server.live_connections(), 1);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn handler_panic_is_a_per_request_hy000_and_keeps_the_session() {
    let pki = Pki::generate();
    let stub = StubFactory::panic(StubCall::ExecDirect);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "panicking handler");
    assert_eq!(server.live_connections(), 1, "the channel stays open");

    let started = Instant::now();
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!(started.elapsed() < WAIT, "the follow-up call is bounded");
    assert_eq!(server.live_connections(), 1);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn connection_cancel_reports_hy008_and_the_session_survives() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::Connect);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let env = allocate_env(&driver);
    let dbc = allocate_dbc(&driver, env);
    // Bound the worst-case thread join: a broken cancel would otherwise wait
    // for the login deadline. The cancel acknowledgement shares the target
    // connect operation's deadline.
    set_login_timeout(dbc, 2);
    let dbc_token = dbc as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        connect(&driver, dbc_token as flex_odbc_test_harness::SQLHANDLE)
    });
    block.wait_started();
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
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "cancelled connect");

    block.release();
    assert_eq!(
        connect(&driver, dbc),
        SQL_SUCCESS,
        "a later connect succeeds: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(server.live_connections(), 1);

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

/// One integer column and one row, with `has_more` set so a fetch follows.
fn has_more_integer_page() -> (flex_odbc_proto::Result, flex_odbc_proto::Page) {
    use flex_odbc_proto::{Cell, Column, Page, Result, Row, Value, value};

    let column = Column {
        name: "n".to_owned(),
        type_code: 4,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    };
    let row = Row {
        cells: vec![Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Integer(1)),
            }),
        }],
        bookmark: 0,
    };
    (
        Result {
            columns: vec![column],
        },
        Page {
            rows: vec![row],
            has_more: true,
            ..Default::default()
        },
    )
}

#[test]
fn statement_cancel_during_execute_reports_hy008_and_the_session_survives() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::Execute);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        prepare(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        driver.execute(stmt_token as flex_odbc_test_harness::SQLHANDLE)
    });
    block.wait_started();
    assert_eq!(
        driver.cancel(stmt),
        SQL_SUCCESS,
        "the statement cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the execute thread finishes"),
        SQL_ERROR,
        "the cancelled execute fails"
    );
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled execute");

    block.release();
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "a later call succeeds: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(server.live_connections(), 1);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn statement_cancel_during_fetch_reports_hy008_and_the_session_survives() {
    let pki = Pki::generate();
    let (result, page) = has_more_integer_page();
    let (stub, mut block) = StubFactory::page_before_blocked_fetch(result, page);
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // The buffered first row is returned without a request; the next fetch
    // crosses the wire and blocks in the stub.
    assert_eq!(driver.fetch(stmt), SQL_SUCCESS);

    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        driver.fetch(stmt_token as flex_odbc_test_harness::SQLHANDLE)
    });
    block.wait_started();
    assert_eq!(
        driver.cancel_handle(SQL_HANDLE_STMT, stmt),
        SQL_SUCCESS,
        "the statement cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the fetch thread finishes"),
        SQL_ERROR,
        "the cancelled fetch fails"
    );
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancelled fetch");

    block.release();
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "a later call succeeds: {}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(server.live_connections(), 1);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn server_shutdown_is_08s01_and_never_reconnects() {
    let pki = Pki::generate();
    let mut server = start_csv_server(&pki, Some(TOKEN), None);
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);

    server.stop();
    assert_eq!(server.live_connections(), 0);

    let started = Instant::now();
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "exec_direct after server shutdown",
    );
    assert!(
        started.elapsed() < WAIT,
        "the closed channel fails promptly"
    );

    let started = Instant::now();
    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "second exec_direct after shutdown",
    );
    assert!(
        started.elapsed() < WAIT,
        "no reconnect is attempted and the call fails fast"
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

fn run_cli(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_flex-odbc-test-harness"))
        .args(args)
        .output()
        .expect("spawn the harness");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

#[test]
fn cli_rejects_the_retired_grpc_flag() {
    let (success, output) = run_cli(&["--grpc"]);
    assert!(!success, "--grpc is no longer an argument");
    assert!(
        output.contains("unknown argument") && output.contains("--grpc"),
        "the message must name the unknown argument: {output}"
    );
}

#[test]
fn cli_lifecycle_and_query_waves_pass() {
    let (success, output) = run_cli(&["--library"]);
    assert!(success, "the in-process lifecycle failed: {output}");
    assert!(
        output.contains("PASS  grpc lifecycle"),
        "the in-process lifecycle should pass: {output}"
    );

    let (success, output) = run_cli(&["--library", "--replay", "--queries"]);
    assert!(success, "the in-process waves failed: {output}");
    let summaries: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|line| line.ends_with(" failed"))
        .collect();
    assert!(
        summaries
            .iter()
            .any(|line| line.contains(" pending, 0 failed")),
        "the replay summary should end 0 failed: {output}"
    );
    assert!(
        summaries
            .iter()
            .any(|line| !line.contains("pending") && line.ends_with(" passed, 0 failed")),
        "the query summary should end 0 failed: {output}"
    );
}

fn envelope(request_id: u64, body: request::Body) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(body),
    }
}

fn oauth2(access_token: &str) -> OAuth2Auth {
    OAuth2Auth {
        access_token: access_token.to_owned(),
        token_type: "Bearer".to_owned(),
        ..Default::default()
    }
}

async fn call_sidecar(
    client: &mut SidecarClient<Channel>,
    token: &str,
    request: Request,
) -> Response {
    let mut tonic_request = flex_odbc_proto::tonic::Request::new(request);
    tonic_request.metadata_mut().insert(
        "authorization",
        format!("Bearer {token}")
            .parse()
            .expect("authorization metadata"),
    );
    tokio::time::timeout(WAIT, client.call(tonic_request))
        .await
        .expect("the sidecar call completes")
        .expect("the sidecar call succeeds")
        .into_inner()
}

fn operation(response: Response) -> flex_odbc_proto::OperationResponse {
    match response.body {
        Some(response::Body::Operation(operation)) => operation,
        other => panic!("expected an operation reply, got {other:?}"),
    }
}

fn refresh_reply(response: Response) -> flex_odbc_proto::RefreshAuthResponse {
    match response.body {
        Some(response::Body::RefreshAuth(reply)) => reply,
        other => panic!("expected a refresh_auth reply, got {other:?}"),
    }
}

async fn open_client(pki: &Pki, port: u16) -> SidecarClient<Channel> {
    let endpoint =
        Endpoint::from_shared(format!("https://127.0.0.1:{port}")).expect("gRPC endpoint");
    let endpoint = endpoint
        .tls_config(
            ClientTlsConfig::new()
                .ca_certificate(Certificate::from_pem(pki.server_cert.clone()))
                .domain_name("localhost"),
        )
        .expect("client TLS");
    SidecarClient::new(endpoint.connect().await.expect("connect the test channel"))
}

#[test]
fn csv_sample_drives_the_refresh_wire_contract() {
    let sample_data = flex_odbc_test_support::EnvGuard::new();
    sample_data.set(
        flex_odbc_test_harness::SAMPLE_DATA_ENV,
        flex_odbc_test_harness::query_baselines::data_dir(),
    );
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");

    runtime.block_on(async {
        let mut client = open_client(&pki, server.local_addr().port()).await;

        let hello = call_sidecar(
            &mut client,
            TOKEN,
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        match hello.body {
            Some(response::Body::Hello(hello)) => {
                assert!(hello.supports_auth_refresh, "the sample advertises refresh");
            }
            other => panic!("expected a hello reply, got {other:?}"),
        }

        let env = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
            )
            .await,
        );
        assert!(env.success);

        let allocated = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
            )
            .await,
        );
        assert!(allocated.success);
        let connection_id = allocated.connection_id;

        let connected = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    4,
                    request::Body::Connect(ConnectRequest {
                        connection_string: "DSN=mock".to_owned(),
                        connection_id,
                        auth: None,
                    }),
                ),
            )
            .await,
        );
        assert!(connected.success, "connect: {:?}", connected.sql_state);

        let refreshed = refresh_reply(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    5,
                    request::Body::RefreshAuth(RefreshAuthRequest {
                        connection_id,
                        auth: Some(oauth2("refreshed-access-token")),
                    }),
                ),
            )
            .await,
        );
        assert!(refreshed.success);
        assert!(refreshed.sql_state.is_empty());

        let malformed = refresh_reply(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    6,
                    request::Body::RefreshAuth(RefreshAuthRequest {
                        connection_id,
                        auth: Some(oauth2("")),
                    }),
                ),
            )
            .await,
        );
        assert!(!malformed.success);
        assert_eq!(malformed.sql_state, "HY000");

        let executed = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    7,
                    request::Body::ExecDirect(ExecDirectRequest {
                        connection_id,
                        statement_id: 1,
                        query: "select customer_id from customers order by customer_id".to_owned(),
                        max_rows: 0,
                        ..Default::default()
                    }),
                ),
            )
            .await,
        );
        assert!(executed.success, "the session stays usable");

        let disconnected = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    8,
                    request::Body::Disconnect(DisconnectRequest { connection_id }),
                ),
            )
            .await,
        );
        assert!(disconnected.success);

        let closed = refresh_reply(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(
                    9,
                    request::Body::RefreshAuth(RefreshAuthRequest {
                        connection_id,
                        auth: Some(oauth2("after-disconnect")),
                    }),
                ),
            )
            .await,
        );
        assert!(!closed.success);
        assert_eq!(closed.sql_state, "08003");

        let freed = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(10, request::Body::FreeEnv(FreeEnvRequest {})),
            )
            .await,
        );
        assert!(freed.success);
    });
}

#[test]
fn sidecar_without_the_capability_stays_usable() {
    let pki = Pki::generate();
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        StubFactory::ok(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");

    runtime.block_on(async {
        let mut client = open_client(&pki, server.local_addr().port()).await;

        let hello = call_sidecar(
            &mut client,
            TOKEN,
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        match hello.body {
            Some(response::Body::Hello(hello)) => {
                assert!(
                    !hello.supports_auth_refresh,
                    "the stub advertises no refresh"
                );
            }
            other => panic!("expected a hello reply, got {other:?}"),
        }

        assert!(
            operation(
                call_sidecar(
                    &mut client,
                    TOKEN,
                    envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
                )
                .await,
            )
            .success
        );
        let connection_id = operation(
            call_sidecar(
                &mut client,
                TOKEN,
                envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
            )
            .await,
        )
        .connection_id;
        assert!(
            operation(
                call_sidecar(
                    &mut client,
                    TOKEN,
                    envelope(
                        4,
                        request::Body::Connect(ConnectRequest {
                            connection_string: "DSN=mock".to_owned(),
                            connection_id,
                            auth: None,
                        }),
                    ),
                )
                .await,
            )
            .success
        );
        assert!(
            operation(
                call_sidecar(
                    &mut client,
                    TOKEN,
                    envelope(
                        5,
                        request::Body::ExecDirect(ExecDirectRequest {
                            connection_id,
                            statement_id: 1,
                            query: "select 1".to_owned(),
                            max_rows: 0,
                            ..Default::default()
                        }),
                    ),
                )
                .await,
            )
            .success,
            "a sidecar without the capability keeps its connection usable"
        );
    });
}

#[test]
fn cli_starts_each_sidecar_once_over_grpc() {
    let mock = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
    let sidecar = format!("\"{mock}\"");
    let (success, output) = run_cli(&["--library", "--sidecar", &sidecar, "--replay", "--queries"]);
    assert!(success, "the sidecar wave failed: {output}");
    assert!(
        output.contains(&format!("PASS  {sidecar}")),
        "the sidecar should pass: {output}"
    );
    assert!(
        output.contains("all 1 sidecar(s) passed"),
        "one sidecar should pass: {output}"
    );
    assert!(
        output.contains("0 failed"),
        "the replay and query waves should have no failures: {output}"
    );
}
