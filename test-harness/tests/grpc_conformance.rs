// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! End-to-end gRPC conformance (Phase 7; ADR 0007, ADR 0008).
//!
//! These scenarios need a real loopback listener, minted TLS material, and a
//! per-channel CSV session. Every test installs a `GrpcConfig` that mutates
//! process-global environment variables; the file must run with
//! `--test-threads=1`.

use std::process::Command;
use std::time::{Duration, Instant};

use flex_odbc::odbc::convert::types::SQL_VARCHAR;
use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{
    AllocConnectRequest, AllocEnvRequest, ConnectRequest, DisconnectRequest, ExecDirectRequest,
    FreeEnvRequest, HelloRequest, OAuth2Auth, RefreshAuthRequest, Request, Response, request,
    response,
};
use flex_odbc_rust_sample::CUSTOMER_TYPES_SQL;
use flex_odbc_test_harness::function_baseline_replay::{
    CallAttribution, baseline_expects_success, call_attribution, call_attribution_with_type_info,
    skip_for_unsupported,
};
use flex_odbc_test_harness::grpc_conformance::{
    GrpcConfig, GrpcConfigOptions, Pki, StubCall, StubFactory, WAIT, start_csv_server,
    wait_for_live,
};
use flex_odbc_test_harness::{
    DriverApi, FilterArg, LibraryDriver, ParameterValuePointer, SQL_ATTR_LOGIN_TIMEOUT,
    SQL_ATTR_ODBC_VERSION, SQL_ATTR_QUERY_TIMEOUT, SQL_C_CHAR, SQL_ERROR, SQL_HANDLE_DBC,
    SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NO_DATA, SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3,
    SQL_PARAM_INPUT, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLSetConnectAttr, SQLSetStmtAttr,
    query_baseline_replay, query_baselines,
};

const TOKEN: &str = "matrix-token";

/// The starter's declared sidecar-attributed gaps: declared gaps sorted.
const EXPECTED_STARTER_GAPS: [&str; 14] = [
    "SQLColumnPrivileges",
    "SQLColumns",
    "SQLForeignKeys",
    "SQLGetConnectAttr",
    "SQLGetStmtAttr",
    "SQLPrimaryKeys",
    "SQLProcedureColumns",
    "SQLProcedures",
    "SQLSetConnectAttr",
    "SQLSetStmtAttr",
    "SQLSpecialColumns",
    "SQLStatistics",
    "SQLTablePrivileges",
    "SQLTables",
];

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
        exec_query(&driver, stmt, CUSTOMER_TYPES_SQL),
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
    let cases: Vec<_> = query_baselines::query_cases()
        .expect("query baselines load")
        .into_iter()
        .filter(|case| case.name == "customer_types" || case.name == "longvarchar_20kb")
        .collect();
    assert_eq!(cases.len(), 2, "the starter implements two query cases");
    let outcomes = query_baseline_replay::run_query_cases(&driver, &cases);
    assert_eq!(outcomes.len(), 2, "only the starter cases run");
    for outcome in &outcomes {
        assert!(
            outcome.result.is_ok(),
            "{}: {:?}",
            outcome.name,
            outcome.result
        );
    }
}

#[test]
fn grpc_starter_transport_contract() {
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(TOKEN), None);
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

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
        let declared = match hello.body {
            Some(response::Body::Hello(hello)) => hello.unimplemented_functions,
            other => panic!("expected a hello reply, got {other:?}"),
        };
        let expected: Vec<String> = EXPECTED_STARTER_GAPS
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        assert_eq!(declared, expected, "the starter's declared gaps");
    });

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select * from nowhere"),
        SQL_ERROR
    );
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "non-fixture SQLExecDirect",
    );
    assert_eq!(
        driver.tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null()
        ),
        SQL_ERROR
    );
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "SQLTables");
    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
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
fn oversize_reply_is_a_per_request_hy000_and_keeps_the_session() {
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
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "oversize reply");

    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn per_request_timeout_keeps_the_session_alive() {
    let pki = Pki::generate();
    let (stub, mut block) = StubFactory::block_until_released(StubCall::ExecDirect);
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

    let stmt_token = stmt as usize;
    let worker = std::thread::spawn(move || {
        let driver = LibraryDriver::default();
        exec_query(
            &driver,
            stmt_token as flex_odbc_test_harness::SQLHANDLE,
            "select 1",
        )
    });
    block.wait_started();
    // The host's 1 s query deadline fires while the stub still holds the call.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !worker.is_finished() {
        if Instant::now() >= deadline {
            block.release();
            let _ = worker.join();
            panic!("the host's 1 s query deadline did not fire while the stub was blocked");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let return_code = worker.join().expect("the timed-out exec_direct worker");
    assert_eq!(return_code, SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "delayed exec_direct");
    assert_eq!(server.live_connections(), 1, "the channel stays open");

    block.release();
    // The released handler drops the server's data-slot guard a moment later;
    // retry a HY010 refusal instead of racing the guard drop.
    let deadline = Instant::now() + Duration::from_secs(10);
    let follow_up = loop {
        let return_code = exec_query(&driver, stmt, "select 1");
        if return_code == SQL_SUCCESS {
            break return_code;
        }
        assert_eq!(return_code, SQL_ERROR, "the follow-up execute");
        flex_odbc_test_harness::expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "HY010",
            "the released handler still holds the data slot",
        );
        assert!(
            Instant::now() < deadline,
            "the released handler never freed the data slot: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        follow_up,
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
        nullability: None,
        detail: None,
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
fn describe_param_cache_sends_one_frame_per_current_query_over_grpc() {
    let pki = Pki::generate();
    let (result, page) = has_more_integer_page();
    let stub = StubFactory::exec_direct_operation(flex_odbc_proto::OperationResponse {
        success: true,
        result: Some(result),
        page: Some(page),
        ..Default::default()
    });
    let counter = stub.describe_param_counter();
    let server = flex_odbc_test_harness::grpc_conformance::GrpcServer::start(
        flex_odbc_test_harness::grpc_conformance::server_config(&pki, Some(TOKEN), None),
        stub,
    );
    let _config = GrpcConfig::new(server.local_addr(), options(&pki.server_cert, Some(TOKEN)));

    let driver = driver();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    let query = "select * from customers where name = ? and id = ?";
    assert_eq!(
        prepare(&driver, stmt, query),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let metadata = driver.describe_param(stmt, 1);
    assert_eq!(
        metadata,
        (SQL_SUCCESS, 12, 10, 0, 1),
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        driver.describe_param(stmt, 1),
        metadata,
        "the cached metadata is identical"
    );
    assert_eq!(counter.count(), 1, "two describes send one frame");

    // Re-preparing invalidates the cached record.
    assert_eq!(
        prepare(&driver, stmt, query),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.describe_param(stmt, 1), metadata);
    assert_eq!(counter.count(), 2);

    // A direct execute replaces the prepared query; its describe sends a
    // fresh frame.
    assert_eq!(
        exec_query(&driver, stmt, "select customer_id from customers"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.describe_param(stmt, 1), metadata);
    assert_eq!(counter.count(), 3);

    // Closing the direct-execute cursor returns the statement to idle, so the
    // host rejects SQLDescribeParam before sending a frame.
    assert_eq!(driver.close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(driver.describe_param(stmt, 1).0, SQL_ERROR);
    flex_odbc_test_harness::expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "closed direct-execute cursor",
    );
    assert_eq!(counter.count(), 3);

    // SQLExecute keeps the prepared query's cache; cursor close invalidates it.
    assert_eq!(
        prepare(&driver, stmt, query),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.describe_param(stmt, 1), metadata);
    assert_eq!(counter.count(), 4);
    for parameter in [1, 2] {
        assert_eq!(
            driver.bind_parameter(
                stmt,
                parameter,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                ParameterValuePointer::Buffer,
                Some(10),
                Some(0),
            ),
            SQL_SUCCESS
        );
    }
    assert_eq!(
        driver.execute(stmt),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(driver.describe_param(stmt, 1), metadata);
    assert_eq!(counter.count(), 4, "execute keeps the cache");
    assert_eq!(driver.close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(driver.describe_param(stmt, 1), metadata);
    assert_eq!(counter.count(), 5, "cursor close invalidates the cache");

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

/// The mock's `--sidecar` argument: one quoted command-line element.
fn mock_sidecar() -> String {
    format!("\"{}\"", env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

/// Run the harness with a clean mock-control environment plus `envs`.
///
/// The controls are process-global to the spawned sidecar; the harness itself
/// must ignore them and learn the declaration list from the hello reply.
fn run_cli_with_env(args: &[&str], envs: &[(&str, &str)]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flex-odbc-test-harness"));
    command.args(args);
    for name in [
        "MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS",
        "MOCK_SIDECAR_MODE",
        "MOCK_SIDECAR_SQLSTATE",
    ] {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    let output = command.output().expect("spawn the harness");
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
    // A base invocation is the unified run; the in-process CSV server is a
    // reduced starter, so the lifecycle passes as step 0 while the replay tier
    // fails overall. Only the lifecycle is asserted here, so filter the replay
    // to one scenario; the full wave is covered by function_baseline_replay.rs.
    let (_, output) = run_cli(&["--library", "--scenario", "get_data_by_column"]);
    assert!(
        output.contains("PASS  grpc lifecycle"),
        "the in-process lifecycle should pass: {output}"
    );
    assert!(
        output.contains("SUMMARY tier=lifecycle passed=1 failed=0"),
        "the lifecycle summary should be green: {output}"
    );

    let (success, output) = run_cli(&["--library", "--queries", "--case", "customer_types"]);
    assert!(success, "the in-process query wave failed: {output}");
    assert!(
        output.contains("PASS  customer_types"),
        "the starter case should pass: {output}"
    );
    assert!(
        output.contains("1 passed, 0 failed"),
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
        expires_at_unix_seconds: 0,
        scope: String::new(),
        issuer: String::new(),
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
                        query: CUSTOMER_TYPES_SQL.to_owned(),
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
    // One scenario and one query case keep both waves; the sidecar count does
    // not depend on the wave size.
    let (success, output) = run_cli(&[
        "--library",
        "--sidecar",
        &sidecar,
        "--replay",
        "--queries",
        "--scenario",
        "get_data_by_column",
        "--case",
        "customer_types",
    ]);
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

// -------------------------------------------------------------------------
// `--case` (query-only bisection) and `--allow-unsupported` (starters)
// -------------------------------------------------------------------------

#[test]
fn cli_case_selects_one_query_case() {
    let cases = query_baselines::query_cases().expect("query cases");
    assert!(
        cases.len() >= 2,
        "the fixture needs at least two query cases"
    );
    let first = cases[0].name.clone();
    let second = cases[1].name.clone();
    // The in-process server is the reduced starter, so selection and fixture
    // order are proved against the strict mock.
    let sidecar = mock_sidecar();

    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--queries",
            "--case",
            &first,
        ],
        &[],
    );
    assert!(success, "one selected case failed: {output}");
    assert!(
        output.contains(&format!("PASS  {first}")),
        "the selected case should pass: {output}"
    );
    assert!(
        !output.contains(&format!("PASS  {second}")),
        "only the selected case runs: {output}"
    );
    assert!(
        output.contains("1 passed, 0 failed"),
        "the query summary counts the selection: {output}"
    );

    // Argument order does not change fixture order.
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--queries",
            "--case",
            &second,
            "--case",
            &first,
        ],
        &[],
    );
    assert!(success, "the reversed selection failed: {output}");
    let second_at = output
        .find(&format!("PASS  {second}"))
        .expect("second case");
    let first_at = output.find(&format!("PASS  {first}")).expect("first case");
    assert!(
        first_at < second_at,
        "selected cases keep fixture order: {output}"
    );
    assert!(
        output.contains("2 passed, 0 failed"),
        "both selected cases pass: {output}"
    );
}

#[test]
fn cli_unknown_case_is_an_error_naming_it() {
    let (success, output) = run_cli(&["--library", "--queries", "--case", "no-such-case"]);
    assert!(!success, "an unknown case must fail the run");
    assert!(
        output.contains("no-such-case"),
        "the error must name the unknown case: {output}"
    );
    assert!(
        output.to_ascii_lowercase().contains("unknown"),
        "the error must say the case is unknown: {output}"
    );
    assert!(
        !output.contains("PASS  "),
        "nothing runs after an unknown case: {output}"
    );
}

#[test]
fn cli_case_requires_the_query_wave() {
    let name = "customer_types";

    // The unified form is query-bearing, so only the replay-only and
    // parameter-only aliases reject --case.
    for args in [
        vec!["--library", "--replay", "--case", name],
        vec!["--library", "--parameters", "--case", name],
    ] {
        let (success, output) = run_cli(&args);
        assert!(
            !success,
            "--case outside a query-bearing run must fail: {output}"
        );
        assert!(
            output.contains("--case")
                && output.contains("requires")
                && output.contains("query-bearing"),
            "the error must state --case requires a query-bearing run: {output}"
        );
    }

    let (success, output) = run_cli(&["--library", "--queries", "--case", name]);
    assert!(success, "--case with --queries must run: {output}");
}

#[test]
fn cli_allow_unsupported_requires_a_replayed_function_wave() {
    // No replay-bearing tier: a usage error before any run.
    let (success, output) =
        run_cli_with_env(&["--library", "--queries", "--allow-unsupported"], &[]);
    assert!(!success, "the flag requires a replay-bearing run: {output}");
    assert!(
        output.contains("--allow-unsupported") && output.contains("replay-bearing"),
        "the error must state --allow-unsupported requires a replay-bearing run: {output}"
    );
}

#[test]
fn cli_allow_unsupported_rejects_a_strict_sidecar() {
    let sidecar = mock_sidecar();
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--replay",
            "--allow-unsupported",
        ],
        &[],
    );
    assert!(
        !success,
        "the mock declares nothing and must reject the flag"
    );
    assert!(
        output.contains("declares no unimplemented functions"),
        "the error must name the strict sidecar: {output}"
    );
    assert!(
        output.contains("--allow-unsupported"),
        "the error must name the flag: {output}"
    );
}

#[test]
fn cli_in_process_rejects_allow_unsupported_with_replay() {
    // The in-process CSV server declares no unimplemented functions, so the
    // flag is rejected before any server starts.
    let (success, output) =
        run_cli_with_env(&["--library", "--replay", "--allow-unsupported"], &[]);
    assert!(
        !success,
        "the in-process CSV server must reject --allow-unsupported: {output}"
    );
    assert!(
        output.contains("declares no unimplemented functions"),
        "the rejection must say the in-process server declares nothing: {output}"
    );
}

#[test]
fn cli_declared_function_hyc00_skips_and_reports_coverage() {
    let sidecar = mock_sidecar();
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--replay",
            "--allow-unsupported",
            "--scenario",
            "sql_columns_table",
        ],
        &[("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", "SQLColumns")],
    );
    assert!(
        success,
        "declared SQLColumns scenarios should skip: {output}"
    );
    assert!(
        output.contains("SKIP  "),
        "a declared function's HYC00 is a skip: {output}"
    );
    assert!(
        output.contains("SQLColumns") && output.contains("HYC00"),
        "the skip names the function and SQLSTATE: {output}"
    );
    assert!(
        output.contains("declared unimplemented by the sidecar"),
        "the skip explains the attribution: {output}"
    );
    assert!(
        output.contains("COVERAGE  SQLColumns  not implemented"),
        "the coverage table lists the declared gap: {output}"
    );
    assert!(
        output.contains(" skipped,"),
        "the replay summary counts skips: {output}"
    );
    assert!(
        output.contains("0 failed"),
        "no scenario fails when a declared function is the only failure: {output}"
    );
}

#[test]
fn cli_declared_host_local_function_is_stale() {
    let sidecar = mock_sidecar();
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--replay",
            "--allow-unsupported",
            "--scenario",
            "get_data_by_column",
        ],
        &[("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", "SQLGetData")],
    );
    assert!(!success, "a declaration that keeps working is stale");
    assert!(
        output.contains("stale declaration") && output.contains("SQLGetData"),
        "the stale declaration is named: {output}"
    );
    assert!(
        output.contains("COVERAGE  SQLGetData  implemented"),
        "a host-local function keeps working and is reported: {output}"
    );
    assert!(
        !output.contains("SKIP  "),
        "a host-local call is never attributed to the sidecar: {output}"
    );
}

#[test]
fn cli_stale_declaration_for_an_unexercised_function_fails() {
    let sidecar = mock_sidecar();
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--replay",
            "--allow-unsupported",
            "--scenario",
            "get_data_by_column",
        ],
        &[("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", "SQLSetConnectAttr")],
    );
    assert!(!success, "an unexercised declaration is stale");
    assert!(
        output.contains("stale declaration") && output.contains("SQLSetConnectAttr"),
        "the unexercised declaration is named: {output}"
    );
    assert!(
        output.contains("COVERAGE  SQLSetConnectAttr  not exercised"),
        "the coverage table reports the missing exercise: {output}"
    );
}

#[test]
fn cli_undeclared_hyc00_fails_even_with_the_flag() {
    let sidecar = mock_sidecar();
    let (success, output) = run_cli_with_env(
        &[
            "--library",
            "--sidecar",
            &sidecar,
            "--replay",
            "--allow-unsupported",
            "--scenario",
            "sql_columns_table",
            "--scenario",
            "exec_direct_valid_select",
        ],
        &[
            ("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", "SQLColumns"),
            ("MOCK_SIDECAR_MODE", "exec-fail"),
            ("MOCK_SIDECAR_SQLSTATE", "HYC00"),
        ],
    );
    assert!(!success, "an undeclared HYC00 must fail the run");
    assert!(
        output.contains("SKIP  sql_columns_table"),
        "the declared catalog scenario still skips: {output}"
    );
    assert!(
        !output.contains("SQLExecDirect returned"),
        "an undeclared function's HYC00 is never attributed to the sidecar: {output}"
    );
    assert!(
        output.contains("FAIL  "),
        "an undeclared HYC00 produces a scenario failure: {output}"
    );
}

#[test]
fn skip_predicate_attribution_and_state() {
    use CallAttribution::{HostLocal, HostPreRoundTrip, Sidecar};

    assert_eq!(call_attribution("SQLColumns"), Sidecar);
    assert_eq!(call_attribution("SQLPrepare"), Sidecar);
    assert_eq!(call_attribution("SQLDescribeParam"), Sidecar);
    assert_eq!(call_attribution("SQLSetStmtAttr"), Sidecar);
    assert_eq!(call_attribution("SQLGetData"), HostLocal);
    assert_eq!(call_attribution("SQLBindCol"), HostLocal);
    assert_eq!(call_attribution("SQLGetFunctions"), HostLocal);
    assert_eq!(call_attribution("SQLGetTypeInfo"), Sidecar);
    assert_eq!(
        call_attribution_with_type_info("SQLGetTypeInfo", true),
        Sidecar
    );
    assert_eq!(
        call_attribution_with_type_info("SQLGetTypeInfo", false),
        HostLocal
    );
    assert_eq!(call_attribution("SQLBrowseConnect"), HostLocal);
    assert_eq!(call_attribution("SQLExecDirect"), HostPreRoundTrip);
    assert_eq!(call_attribution("SQLExecute"), HostPreRoundTrip);
    assert_eq!(call_attribution("SQLFetch"), HostPreRoundTrip);
    assert_eq!(call_attribution("SQLGetInfo"), HostPreRoundTrip);
    assert_eq!(call_attribution("SQLDriverConnect"), HostPreRoundTrip);

    assert!(baseline_expects_success(SQL_SUCCESS));
    assert!(baseline_expects_success(SQL_SUCCESS_WITH_INFO));
    assert!(!baseline_expects_success(SQL_ERROR));
    assert!(!baseline_expects_success(SQL_NO_DATA));

    let columns = vec!["SQLColumns".to_owned()];
    assert!(skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_ERROR,
        Some("HYC00")
    ));
    assert!(skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_ERROR,
        Some("IM001")
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLTables",
        true,
        SQL_ERROR,
        Some("HYC00")
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLColumns",
        false,
        SQL_ERROR,
        Some("HYC00")
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_SUCCESS,
        Some("HYC00")
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_ERROR,
        Some("HY000")
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_ERROR,
        None
    ));
    assert!(!skip_for_unsupported(
        &columns,
        "SQLColumns",
        true,
        SQL_ERROR,
        Some("hyc00")
    ));

    let get_data = vec!["SQLGetData".to_owned()];
    assert!(!skip_for_unsupported(
        &get_data,
        "SQLGetData",
        true,
        SQL_ERROR,
        Some("HYC00")
    ));
    let exec_direct = vec!["SQLExecDirect".to_owned()];
    assert!(!skip_for_unsupported(
        &exec_direct,
        "SQLExecDirect",
        true,
        SQL_ERROR,
        Some("HYC00")
    ));
}

#[test]
fn raw_hello_without_get_info_bit_receives_no_advertisement() {
    let env = flex_odbc_test_support::EnvGuard::new();
    env.set("MOCK_SIDECAR_GET_INFO_VALUES", "SQL_GROUP_BY=1");
    env.remove("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES");
    env.remove("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED");
    let server = flex_odbc_test_support::GrpcCommandServer::start(&mock_sidecar())
        .expect("start the gRPC mock");
    let pem = std::fs::read(server.ca_path()).expect("read the fixture certificate");
    let token = std::fs::read_to_string(server.token_path()).expect("read the fixture token");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");

    runtime.block_on(async {
        let endpoint = Endpoint::from_shared(server.endpoint())
            .expect("gRPC endpoint")
            .tls_config(
                ClientTlsConfig::new()
                    .ca_certificate(Certificate::from_pem(pem))
                    .domain_name("localhost"),
            )
            .expect("client TLS");
        let mut client =
            SidecarClient::new(endpoint.connect().await.expect("connect the test channel"));
        // HelloRequest::default() omits supports_get_info_advertisement, like an
        // old host.
        let hello = call_sidecar(
            &mut client,
            token.trim(),
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        match hello.body {
            Some(response::Body::Hello(hello)) => {
                assert!(
                    !hello.supports_get_info_advertisement,
                    "the response bit is set only for a host that asked"
                );
                assert!(
                    hello.get_info_values.is_empty(),
                    "the list is omitted for an old host: {:?}",
                    hello.get_info_values
                );
            }
            other => panic!("expected a hello reply, got {other:?}"),
        }
    });
}
