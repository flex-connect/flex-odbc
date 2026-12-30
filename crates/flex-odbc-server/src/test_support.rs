//! Shared helpers for the server tests: minted TLS material, a bounded-wait
//! server thread, and a generated TLS client.

use std::net::SocketAddr;
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::Request as TonicRequest;
use flex_odbc_proto::tonic::metadata::AsciiMetadataValue;
use flex_odbc_proto::tonic::transport::{
    Certificate, Channel, ClientTlsConfig, Endpoint, Identity,
};
use flex_odbc_proto::{Request, Response};

use crate::{BoundServer, TlsIdentity};

/// Bound on every test wait, so a regression fails instead of hanging.
/// Generous enough to survive parallel test load.
pub(crate) const WAIT: Duration = Duration::from_secs(10);

pub(crate) struct Minted {
    pub cert_pem: String,
    pub key_pem: String,
}

pub(crate) fn mint(names: &[&str]) -> Minted {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(names).expect("generate a test certificate");
    Minted {
        cert_pem: cert.pem(),
        key_pem: signing_key.serialize_pem(),
    }
}

/// One run's server and client identities. The server trusts the client's
/// self-signed certificate as its client CA.
pub(crate) struct TestPki {
    pub server: TlsIdentity,
    pub client_cert: String,
    pub client_key: String,
}

impl TestPki {
    pub(crate) fn generate() -> Self {
        let server = mint(&["localhost", "127.0.0.1"]);
        let client = mint(&["localhost"]);
        Self {
            server: TlsIdentity {
                cert_pem: server.cert_pem.into_bytes(),
                key_pem: server.key_pem.into_bytes(),
                client_ca_pem: None,
            },
            client_cert: client.cert_pem,
            client_key: client.key_pem,
        }
    }

    /// The same material with the minted client certificate as the required
    /// client CA.
    pub(crate) fn with_mutual_tls(mut self) -> Self {
        self.server.client_ca_pem = Some(self.client_cert.clone().into_bytes());
        self
    }
}

/// Run `bound`'s accept loop on a scoped thread while `run` acts on the
/// address, then shut the server down and join it.
pub(crate) fn with_server<F, R>(bound: &BoundServer, run: F) -> R
where
    F: FnOnce(SocketAddr) -> R,
{
    let addr = bound.local_addr();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::scope(|scope| {
        let handle = scope.spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("server runtime");
            runtime.block_on(bound.serve(async move {
                shutdown_rx.await.unwrap_or(());
            }))
        });

        // Send the shutdown signal even when `run` panics, so the join cannot
        // hang the test process.
        struct SendOnDrop(Option<tokio::sync::oneshot::Sender<()>>);
        impl Drop for SendOnDrop {
            fn drop(&mut self) {
                if let Some(sender) = self.0.take() {
                    sender.send(()).unwrap_or(());
                }
            }
        }
        let _shutdown = SendOnDrop(Some(shutdown_tx));

        let result = run(addr);
        drop(_shutdown);

        match handle.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => panic!("serve failed: {error}"),
            Err(_) => panic!("the server thread panicked"),
        }
        result
    })
}

pub(crate) fn client_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("client runtime")
}

/// Connect a generated client over TLS. `pki` supplies the trusted server
/// certificate; `with_identity` presents the minted client certificate.
pub(crate) async fn connect(
    addr: SocketAddr,
    pki: &TestPki,
    with_identity: bool,
) -> SidecarClient<Channel> {
    try_connect(addr, pki, with_identity)
        .await
        .expect("client connects")
}

pub(crate) async fn try_connect(
    addr: SocketAddr,
    pki: &TestPki,
    with_identity: bool,
) -> Result<SidecarClient<Channel>, flex_odbc_proto::tonic::transport::Error> {
    let mut tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(pki.server.cert_pem.clone()))
        .domain_name("localhost");
    if with_identity {
        tls = tls.identity(Identity::from_pem(
            pki.client_cert.as_bytes(),
            pki.client_key.as_bytes(),
        ));
    }
    let endpoint = Endpoint::from_shared(format!("https://127.0.0.1:{}", addr.port()))
        .expect("endpoint")
        .connect_timeout(WAIT)
        .tls_config(tls)
        .expect("client TLS");
    endpoint.connect().await.map(SidecarClient::new)
}

pub(crate) fn bearer(token: &str) -> AsciiMetadataValue {
    format!("Bearer {token}")
        .parse()
        .expect("an ASCII authorization value")
}

/// Attach the bearer token, when a token is configured.
pub(crate) fn authorized(
    mut request: TonicRequest<Request>,
    token: Option<&str>,
) -> TonicRequest<Request> {
    if let Some(token) = token {
        request
            .metadata_mut()
            .insert("authorization", bearer(token));
    }
    request
}

pub(crate) async fn call(
    client: &mut SidecarClient<Channel>,
    request: Request,
    token: Option<&str>,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    client
        .call(authorized(TonicRequest::new(request), token))
        .await
        .map(|response| response.into_inner())
}

/// Like [`call`], with an incoming `grpc-timeout` metadata value.
pub(crate) async fn call_with_grpc_timeout(
    client: &mut SidecarClient<Channel>,
    request: Request,
    token: Option<&str>,
    timeout: &str,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    let mut tonic_request = authorized(TonicRequest::new(request), token);
    tonic_request.metadata_mut().insert(
        "grpc-timeout",
        timeout.parse().expect("an ASCII grpc-timeout value"),
    );
    client
        .call(tonic_request)
        .await
        .map(|response| response.into_inner())
}
