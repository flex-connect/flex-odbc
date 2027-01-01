// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK and raw-wire conformance for the mock sidecar's default structured
//! authentication (Phase 10, `mock-default-auth-material`).
//!
//! There is no SQL Server capture; the frozen contract is
//! `docs/test-specs/phase-10/mock-default-auth-material.md`.

use std::path::Path;
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{
    AllocConnectRequest, AllocEnvRequest, AuthMaterial, BasicAuth, BrowseConnectRequest,
    ConnectRequest, HelloRequest, Request, Response, auth_material, request, response,
};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::{EnvGuard, GrpcCommandServer};

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
const WAIT: Duration = Duration::from_secs(60);

fn mock_sidecar() -> String {
    format!("\"{MOCK}\"")
}

fn auth_capabilities() -> (bool, bool) {
    let env = alloc_env();
    let capabilities = {
        let environment =
            flex_odbc::odbc::handles::get_env(flex_odbc::odbc::handles::EnvId::from(env as usize))
                .expect("environment");
        let capabilities = environment.capabilities();
        (
            capabilities.supports_auth_material,
            capabilities.supports_auth_config,
        )
    };
    assert_eq!(
        free_handle(SQL_HANDLE_ENV, env),
        SQL_SUCCESS,
        "SQLFreeHandle(ENV)"
    );
    capabilities
}

#[test]
fn default_mode_hello_advertises_auth_material_only() {
    let config = SidecarConfig::new(Path::new(MOCK));

    // No MOCK_SIDECAR_MODE (cleared by the fixture) is the default mode.
    assert_eq!(
        auth_capabilities(),
        (true, false),
        "the default mode must advertise supports_auth_material without supports_auth_config"
    );

    // The explicit `ok` spelling is the same default mode.
    config.set_mode("ok");
    assert_eq!(
        auth_capabilities(),
        (true, false),
        "MOCK_SIDECAR_MODE=ok must advertise supports_auth_material without supports_auth_config"
    );
}

#[test]
fn auth_none_hello_advertises_neither_auth_bit() {
    let config = SidecarConfig::new(Path::new(MOCK));
    config.set_mode("auth-none");
    assert_eq!(
        auth_capabilities(),
        (false, false),
        "auth-none is the no-bits mode for IM001 tests"
    );
}

#[test]
fn default_mode_connect_with_uid_and_pwd_records_basic_and_omits_pwd() {
    let config = SidecarConfig::new(Path::new(MOCK));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;UID=user;PWD=secret\0".to_vec();
    let mut out = [0u8; 256];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = config.reported();
    assert!(
        report.lines().any(|line| line == "auth basic"),
        "the mock must record the Basic material: {report}"
    );
    assert!(
        report.lines().any(|line| line == "DSN=mock;UID=user;"),
        "the wire connection string must omit PWD: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the wire connection string must not carry PWD: {report}"
    );
    assert!(
        !report.contains("secret"),
        "the password must never reach the report: {report}"
    );
    assert_eq!(
        report
            .lines()
            .filter(|line| *line == "request auth_config")
            .count(),
        0,
        "the material-only default must not send auth_config: {report}"
    );
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn envelope(request_id: u64, body: request::Body) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(body),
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

#[test]
fn default_mode_rejects_malformed_basic_material_with_hy000() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let env = EnvGuard::new();
    env.remove("MOCK_SIDECAR_MODE");
    env.remove("MOCK_SIDECAR_SQLSTATE");
    env.remove("MOCK_SIDECAR_MESSAGE");
    env.remove("MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL");
    env.set("MOCK_SIDECAR_REPORT", &report);

    let server = GrpcCommandServer::start(&mock_sidecar()).expect("start the gRPC mock");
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

        let hello = call_sidecar(
            &mut client,
            token.trim(),
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        let Some(response::Body::Hello(hello)) = hello.body else {
            panic!("expected a hello reply");
        };
        assert!(
            hello.supports_auth_material,
            "the default mode must advertise supports_auth_material"
        );
        assert!(
            !hello.supports_auth_config,
            "the default mode must not advertise supports_auth_config"
        );

        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_env failed");
        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_connect failed");
        let connection_id = allocated.connection_id;

        // The host validates material before sending, so a raw ConnectRequest
        // is the only way to exercise the mock's own malformed-material reply.
        let connected = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    4,
                    request::Body::Connect(ConnectRequest {
                        connection_string: "DSN=mock;UID=user;".to_owned(),
                        connection_id,
                        auth: Some(AuthMaterial {
                            kind: Some(auth_material::Kind::Basic(BasicAuth {
                                user: String::new(),
                                password: "secret".to_owned(),
                            })),
                        }),
                    }),
                ),
            )
            .await,
        );
        assert!(
            !connected.success,
            "malformed Basic must fail: {connected:?}"
        );
        assert_eq!(connected.sql_state, "HY000");
        assert_eq!(
            connected.error_message, "Basic.user is empty",
            "malformed Basic must keep the existing message"
        );
    });

    let report_text = std::fs::read_to_string(&report).unwrap_or_default();
    assert!(
        report_text.lines().any(|line| line == "request connect"),
        "the raw connect must reach the mock: {report_text}"
    );
    assert!(
        report_text.lines().any(|line| line == "DSN=mock;UID=user;"),
        "the wire string is still logged: {report_text}"
    );
    assert!(
        !report_text.contains("auth basic"),
        "malformed material must not be recorded: {report_text}"
    );
    assert!(
        !report_text.contains("secret"),
        "the malformed password must never reach the report: {report_text}"
    );
}

fn browse_reply(response: Response) -> flex_odbc_proto::BrowseConnectResponse {
    match response.body {
        Some(response::Body::BrowseConnect(reply)) => reply,
        other => panic!("expected a browse_connect reply, got {other:?}"),
    }
}

#[test]
fn default_mode_browse_connect_with_basic_material_records_basic_and_completes_with_pwd() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let env = EnvGuard::new();
    env.remove("MOCK_SIDECAR_MODE");
    env.remove("MOCK_SIDECAR_BROWSE_SURROGATE");
    env.remove("MOCK_SIDECAR_BROWSE_WARN");
    env.set("MOCK_SIDECAR_REPORT", &report);

    let server = GrpcCommandServer::start(&mock_sidecar()).expect("start the gRPC mock");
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

        let hello = call_sidecar(
            &mut client,
            token.trim(),
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        let Some(response::Body::Hello(hello)) = hello.body else {
            panic!("expected a hello reply");
        };
        assert!(hello.supports_auth_material);
        assert!(hello.supports_browse_connect);

        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_env failed");
        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_connect failed");
        let connection_id = allocated.connection_id;

        let first = browse_reply(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    4,
                    request::Body::BrowseConnect(BrowseConnectRequest {
                        connection_id,
                        in_connection_string: "DSN=mock;".to_owned(),
                        auth: None,
                    }),
                ),
            )
            .await,
        );
        assert!(first.success, "{first:?}");
        assert!(!first.complete);
        assert_eq!(
            first.out_connection_string,
            "SERVER:Server={db1,db2};UID:User=?;PWD:Password=?"
        );

        let second = browse_reply(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    5,
                    request::Body::BrowseConnect(BrowseConnectRequest {
                        connection_id,
                        in_connection_string: "SERVER=db1;".to_owned(),
                        auth: None,
                    }),
                ),
            )
            .await,
        );
        assert!(second.success, "{second:?}");
        assert!(!second.complete);
        assert_eq!(
            second.out_connection_string,
            "*DATABASE:Database={app,test}"
        );

        // The host drops PWD from the wire string and sends Basic material.
        let third = browse_reply(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    6,
                    request::Body::BrowseConnect(BrowseConnectRequest {
                        connection_id,
                        in_connection_string: "SERVER=db1;UID=alice;DATABASE=app;".to_owned(),
                        auth: Some(AuthMaterial {
                            kind: Some(auth_material::Kind::Basic(BasicAuth {
                                user: "alice".to_owned(),
                                password: "secret".to_owned(),
                            })),
                        }),
                    }),
                ),
            )
            .await,
        );
        assert!(third.success, "{third:?}");
        assert!(third.complete);
        assert_eq!(
            third.out_connection_string, "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
            "completed string restores PWD from Basic material"
        );
        assert!(third.diagnostics.is_empty());
    });

    let report_text = std::fs::read_to_string(&report).unwrap_or_default();
    assert_eq!(
        report_text
            .lines()
            .filter(|line| *line == "request browse_connect")
            .count(),
        3,
        "{report_text}"
    );
    assert!(
        report_text.lines().any(|line| line == "auth basic"),
        "the mock must record the Basic material: {report_text}"
    );
    assert!(
        report_text
            .lines()
            .any(|line| line == "SERVER=db1;UID=alice;DATABASE=app;"),
        "the wire request omits PWD: {report_text}"
    );
    assert!(
        !report_text.contains("PWD="),
        "PWD must not cross the browse wire string: {report_text}"
    );
    assert!(
        !report_text.contains("secret"),
        "the password must never reach the report: {report_text}"
    );
}

#[test]
fn default_mode_rejects_malformed_basic_browse_material_with_hy000() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let env = EnvGuard::new();
    env.remove("MOCK_SIDECAR_MODE");
    env.remove("MOCK_SIDECAR_SQLSTATE");
    env.remove("MOCK_SIDECAR_MESSAGE");
    env.remove("MOCK_SIDECAR_BROWSE_SURROGATE");
    env.set("MOCK_SIDECAR_REPORT", &report);

    let server = GrpcCommandServer::start(&mock_sidecar()).expect("start the gRPC mock");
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

        call_sidecar(
            &mut client,
            token.trim(),
            envelope(1, request::Body::Hello(HelloRequest::default())),
        )
        .await;
        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_env failed");
        let allocated = operation(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
            )
            .await,
        );
        assert!(allocated.success, "alloc_connect failed");
        let connection_id = allocated.connection_id;

        // The host validates material before sending, so a raw BrowseConnectRequest
        // is the only way to exercise the mock's own malformed-material reply.
        let rejected = browse_reply(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    4,
                    request::Body::BrowseConnect(BrowseConnectRequest {
                        connection_id,
                        in_connection_string: "DSN=mock;".to_owned(),
                        auth: Some(AuthMaterial {
                            kind: Some(auth_material::Kind::Basic(BasicAuth {
                                user: String::new(),
                                password: "secret".to_owned(),
                            })),
                        }),
                    }),
                ),
            )
            .await,
        );
        assert!(!rejected.success, "malformed Basic must fail: {rejected:?}");
        assert_eq!(rejected.sql_state, "HY000");
        assert_eq!(rejected.error_message, "Basic.user is empty");
        assert!(!rejected.complete);
        assert!(rejected.out_connection_string.is_empty());
        assert!(rejected.diagnostics.is_empty());

        // The failed request did not advance the browse step.
        let first = browse_reply(
            call_sidecar(
                &mut client,
                token.trim(),
                envelope(
                    5,
                    request::Body::BrowseConnect(BrowseConnectRequest {
                        connection_id,
                        in_connection_string: "DSN=mock;".to_owned(),
                        auth: None,
                    }),
                ),
            )
            .await,
        );
        assert!(first.success, "{first:?}");
        assert!(!first.complete);
        assert_eq!(
            first.out_connection_string, "SERVER:Server={db1,db2};UID:User=?;PWD:Password=?",
            "step 0 remains after the rejected request"
        );
    });

    let report_text = std::fs::read_to_string(&report).unwrap_or_default();
    assert!(
        report_text
            .lines()
            .any(|line| line == "request browse_connect"),
        "{report_text}"
    );
    assert!(
        !report_text.lines().any(|line| line.starts_with("auth ")),
        "malformed material must not be recorded: {report_text}"
    );
    assert!(
        !report_text.contains("secret"),
        "the malformed password must never reach the report: {report_text}"
    );
}
