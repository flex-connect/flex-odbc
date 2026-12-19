// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance tests for server resource bounds (Phase 10).
//!
//! These scenarios drive the real linked SDK against an in-process gRPC
//! listener or the mock sidecar. Every test installs a process-global
//! `GrpcConfig` or `SidecarConfig`; run with `--test-threads=1`.

use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::Request as TonicRequest;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{HelloRequest, Request, Response, request, response};
use flex_odbc_test_harness::grpc_conformance::{
    BlockControl, CsvSessionFactory, GrpcConfig, GrpcConfigOptions, GrpcServer, Pki, StubCall,
    StubFactory, WAIT, server_config, wait_for_live,
};
use flex_odbc_test_harness::{
    DriverApi, LibraryDriver, SQL_ATTR_ODBC_VERSION, SQL_DBMS_NAME, SQL_ERROR, SQL_HANDLE_DBC,
    SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NTS, SQL_OV_ODBC3, SQL_SUCCESS, SQLHANDLE, SQLHSTMT,
    SidecarConfig, alloc_connect, alloc_env, diagnostics, driver_connect, exec_direct,
    expect_sqlstate, expect_success, free_handle, get_info,
};

const TOKEN: &str = "server-bounds-token";

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn set_stmt_attribute(
    stmt: SQLHSTMT,
    attribute: flex_odbc_test_harness::SQLINTEGER,
    value: isize,
) -> flex_odbc_test_harness::SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes pass the
    // value in ValuePtr.
    unsafe {
        flex_odbc_test_harness::SQLSetStmtAttr(
            stmt,
            attribute,
            value as flex_odbc_test_harness::SQLPOINTER,
            0,
        )
    }
}

fn allocate_stmt(dbc: flex_odbc_test_harness::SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = flex_odbc_test_harness::alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    stmt
}

fn connect_mock(dbc: flex_odbc_test_harness::SQLHDBC) {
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

/// Join a worker under a deadline, so a regression reports a failure instead
/// of wedging the test binary.
fn join_bounded<T>(handle: std::thread::JoinHandle<T>, what: &str) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "{what} did not finish within 10 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    handle.join().expect(what)
}

async fn connect_client(addr: SocketAddr, pki: &Pki) -> SidecarClient<Channel> {
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(pki.server_cert.clone()))
        .domain_name("localhost");
    let endpoint = Endpoint::from_shared(format!("https://127.0.0.1:{}", addr.port()))
        .expect("endpoint")
        .connect_timeout(WAIT)
        .tls_config(tls)
        .expect("client TLS");
    SidecarClient::new(endpoint.connect().await.expect("connect"))
}

fn hello_request(request_id: u64) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(request::Body::Hello(HelloRequest::default())),
    }
}

async fn call_hello(
    client: &mut SidecarClient<Channel>,
    request_id: u64,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    let mut request = TonicRequest::new(hello_request(request_id));
    request.metadata_mut().insert(
        "authorization",
        format!("Bearer {TOKEN}").parse().expect("ASCII metadata"),
    );
    client
        .call(request)
        .await
        .map(|response| response.into_inner())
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

fn connect_driver(driver: &dyn DriverApi, dbc: SQLHANDLE) -> flex_odbc_test_harness::SQLRETURN {
    let mut input = b"DSN=grpc;\0".to_vec();
    let mut output = [0u8; 128];
    driver.driver_connect(dbc, &mut input, &mut output).0
}

fn allocate_stmt_driver(driver: &dyn DriverApi, dbc: SQLHANDLE) -> SQLHANDLE {
    let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    assert!(!stmt.is_null());
    stmt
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

/// A concurrent hello burst reaches the handler at most once; a repeated
/// hello on the same channel is rejected.
#[test]
fn concurrent_hello_burst_runs_at_most_one_hello() {
    let pki = Pki::generate();
    let (stub, mut block): (StubFactory, BlockControl) =
        StubFactory::block_until_released(StubCall::Hello);
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("client runtime");
    runtime.block_on(async {
        let mut client = connect_client(server.local_addr(), &pki).await;
        let mut first_client = client.clone();
        let first = tokio::spawn(async move { call_hello(&mut first_client, 1).await });
        block.wait_started();

        let second = tokio::time::timeout(Duration::from_millis(500), call_hello(&mut client, 2))
            .await
            .expect("a concurrent hello must be rejected promptly");
        let error = second.expect_err("a concurrent hello must not reach the handler");
        assert_eq!(
            error.code(),
            flex_odbc_proto::tonic::Code::FailedPrecondition
        );

        block.release();
        let first = tokio::time::timeout(WAIT, first)
            .await
            .expect("the first hello answers after release")
            .expect("the first hello task")
            .expect("the first hello succeeds");
        assert!(matches!(first.body, Some(response::Body::Hello(_))));

        let repeated = tokio::time::timeout(WAIT, call_hello(&mut client, 3))
            .await
            .expect("a repeated hello answers promptly")
            .expect_err("a repeated hello is rejected");
        assert_eq!(
            repeated.code(),
            flex_odbc_proto::tonic::Code::FailedPrecondition
        );
    });
}

/// A connected session is reaped after the server's hard cap. The host's tonic
/// channel reconnects to the still-running listener, so the next call reaches
/// a fresh lazy session with no connection and fails `08003` rather than
/// silently succeeding.
#[test]
fn connected_session_is_reaped_after_the_connected_idle_timeout() {
    let pki = Pki::generate();
    let mut config = server_config(&pki, Some(TOKEN), None);
    config.connected_idle_timeout = Duration::from_millis(200);
    let server = GrpcServer::start(config, CsvSessionFactory);
    let grpc_config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );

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
    assert_eq!(
        connect_driver(&driver, dbc),
        SQL_SUCCESS,
        "SQLDriverConnect: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    wait_for_live(&server, 1);

    // The server reaps the connected session after the hard cap.
    wait_for_live(&server, 0);

    let stmt = allocate_stmt_driver(&driver, dbc);
    let stmt_handle = stmt as usize;
    let call = std::thread::spawn(move || {
        let started = Instant::now();
        let mut sql = b"select 1\0".to_vec();
        let return_code = exec_direct(
            stmt_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        );
        (return_code, started.elapsed())
    });
    let (return_code, elapsed) = join_bounded(call, "the call after the reaper");
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08003",
        "call after the connected session was reaped",
    );
    assert!(elapsed < WAIT, "the call after the reaper fails promptly");
    // The host reconnected to a fresh lazy session, which has no connection.
    wait_for_live(&server, 1);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(grpc_config);
}

/// The server's per-call deadline answers `HYT00` in the envelope reply and
/// keeps the data slot busy until the handler returns.
#[test]
fn server_call_deadline_answers_hyt00_and_keeps_the_slot_busy() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_CALL_TIMEOUT_MS", "300");
    config.set_mode("hang-exec-direct");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_mock(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_mock(second_dbc);

    let first_stmt = allocate_stmt(first_dbc);
    assert_eq!(
        set_stmt_attribute(
            first_stmt,
            flex_odbc_test_harness::SQL_ATTR_QUERY_TIMEOUT,
            5
        ),
        SQL_SUCCESS
    );
    let second_stmt = allocate_stmt(second_dbc);
    assert_eq!(
        set_stmt_attribute(
            second_stmt,
            flex_odbc_test_harness::SQL_ATTR_QUERY_TIMEOUT,
            0
        ),
        SQL_SUCCESS
    );

    let mut sql = b"select 1\0".to_vec();
    let started = Instant::now();
    let first_return = exec_direct(first_stmt, Some(sql.as_mut_slice()), SQL_NTS.into());
    let first_elapsed = started.elapsed();
    assert_eq!(
        first_return, SQL_ERROR,
        "the server deadline must fail the call"
    );
    assert!(
        first_elapsed < Duration::from_millis(1500),
        "the server deadline took {first_elapsed:?}"
    );
    expect_sqlstate(SQL_HANDLE_STMT, first_stmt, "HYT00", "server call deadline");

    // The mock handler still holds for two seconds. A second request must be
    // rejected with HY010 promptly.
    let second_handle = second_stmt as usize;
    let second = std::thread::spawn(move || {
        let started = Instant::now();
        let mut sql = b"select 2\0".to_vec();
        let return_code = exec_direct(
            second_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        );
        (return_code, started.elapsed())
    });
    let (second_return, second_elapsed) = join_bounded(second, "the second exec_direct");
    assert_eq!(
        second_return, SQL_ERROR,
        "a request sent while the abandoned handler still runs is rejected"
    );
    assert!(
        second_elapsed < Duration::from_millis(600),
        "the second request waited {second_elapsed:?}; the server must answer HY010 promptly"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        second_stmt,
        "HY010",
        "second request while busy",
    );

    // After the mock's two-second hold the session is usable again. Poll a
    // non-held request (SQLGetInfo) until it succeeds.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (return_code, _, _) = get_info(second_dbc, SQL_DBMS_NAME, 128, false);
        if return_code == SQL_SUCCESS {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the session did not recover after the hold"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    expect_success(
        free_handle(SQL_HANDLE_STMT, second_stmt),
        "free second stmt",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, first_stmt), "free first stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second dbc");
    expect_success(free_handle(SQL_HANDLE_DBC, first_dbc), "free first dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}
