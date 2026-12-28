//! Red behavioral fixture for the pre-auth connection cap spec
//! (`docs/test-specs/phase-0/refactor-m14-preauth-tcp-cap.md`).
//!
//! These drive the in-process gRPC listener directly and fail on the current
//! tree: the listener does not cap concurrent pre-auth connections at
//! `max_connections`. They pass once the accept loop reserves a pre-auth slot
//! before spawning `serve_connection` and releases it on the first authorized
//! call or connection close.

#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::net::SocketAddr;
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::Request as TonicRequest;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{HelloRequest, Request, Response, request};
use flex_odbc_test_harness::grpc_conformance::{
    GrpcServer, Pki, StubFactory, WAIT, server_config, wait_for_live,
};

const TOKEN: &str = "server-preauth-token";

async fn try_connect(
    addr: SocketAddr,
    pki: &Pki,
) -> Result<SidecarClient<Channel>, flex_odbc_proto::tonic::transport::Error> {
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(pki.server_cert.clone()))
        .domain_name("localhost");
    let endpoint = Endpoint::from_shared(format!("https://127.0.0.1:{}", addr.port()))
        .expect("endpoint")
        .connect_timeout(WAIT)
        .tls_config(tls)
        .expect("client TLS");
    endpoint.connect().await.map(SidecarClient::new)
}

async fn connect(addr: SocketAddr, pki: &Pki) -> SidecarClient<Channel> {
    try_connect(addr, pki).await.expect("client connects")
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

/// Retry a connection until the pre-auth slot is released, bounded by `WAIT`.
async fn connect_within_wait(addr: SocketAddr, pki: &Pki) -> SidecarClient<Channel> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        match try_connect(addr, pki).await {
            Ok(client) => return client,
            Err(error) if tokio::time::Instant::now() < deadline => {
                let _ = error;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) => panic!("the connection was refused after the slot was freed: {error}"),
        }
    }
}

fn client_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("client runtime")
}

/// A second concurrent unauthenticated connection over the pre-auth cap is
/// refused at accept; dropping the first frees the slot.
#[test]
fn pre_auth_connections_are_capped_at_max_connections() {
    let pki = Pki::generate();
    let mut config = server_config(&pki, Some(TOKEN), None);
    config.max_connections = 1;
    config.idle_timeout = Duration::ZERO;
    let server = GrpcServer::start(config, StubFactory::ok());

    client_runtime().block_on(async {
        let first = connect(server.local_addr(), &pki).await;

        let second = try_connect(server.local_addr(), &pki).await;
        assert!(
            second.is_err(),
            "a second pre-auth connection over the cap must be refused at accept"
        );

        drop(first);
        let after_close = connect_within_wait(server.local_addr(), &pki).await;
        drop(after_close);
    });
}

/// A first authorized call releases the connection's pre-auth slot even when
/// the live-session cap refuses the call with `ResourceExhausted`.
#[test]
fn authenticated_connection_releases_pre_auth_slot() {
    let pki = Pki::generate();
    let mut config = server_config(&pki, Some(TOKEN), None);
    config.max_connections = 1;
    config.idle_timeout = Duration::ZERO;
    let server = GrpcServer::start(config, StubFactory::ok());

    client_runtime().block_on(async {
        let mut first = connect(server.local_addr(), &pki).await;
        let hello = tokio::time::timeout(WAIT, call_hello(&mut first, 1))
            .await
            .expect("first hello answers promptly")
            .expect("first hello succeeds");
        assert!(matches!(
            hello.body,
            Some(flex_odbc_proto::response::Body::Hello(_))
        ));
        wait_for_live(&server, 1);

        let mut second = connect(server.local_addr(), &pki).await;
        let refused = tokio::time::timeout(WAIT, call_hello(&mut second, 2))
            .await
            .expect("second hello answers promptly")
            .expect_err("the live-session cap refuses the second session");
        assert_eq!(
            refused.code(),
            flex_odbc_proto::tonic::Code::ResourceExhausted
        );

        let _third = connect(server.local_addr(), &pki).await;

        drop(second);
        drop(first);
        wait_for_live(&server, 0);
    });
}

/// `max_connections = 0` disables the pre-auth cap as well.
#[test]
fn zero_max_connections_allows_unlimited_pre_auth_connections() {
    let pki = Pki::generate();
    let mut config = server_config(&pki, Some(TOKEN), None);
    config.max_connections = 0;
    config.idle_timeout = Duration::ZERO;
    let server = GrpcServer::start(config, StubFactory::ok());

    client_runtime().block_on(async {
        let mut clients = Vec::new();
        for _ in 0..4 {
            clients.push(connect(server.local_addr(), &pki).await);
        }
        assert_eq!(clients.len(), 4);
        drop(clients);
    });
}

/// The idle timeout closes a pre-auth connection and frees its pre-auth slot.
#[test]
fn idle_timeout_closes_pre_auth_connection_and_frees_slot() {
    let pki = Pki::generate();
    let mut config = server_config(&pki, Some(TOKEN), None);
    config.max_connections = 1;
    config.idle_timeout = Duration::from_millis(100);
    let server = GrpcServer::start(config, StubFactory::ok());

    client_runtime().block_on(async {
        let first = connect(server.local_addr(), &pki).await;

        let after_idle = connect_within_wait(server.local_addr(), &pki).await;
        drop(first);
        drop(after_idle);
    });
}
