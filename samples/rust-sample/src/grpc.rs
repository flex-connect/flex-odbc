//! The gRPC server: serve the CSV sample through the flex-odbc-server SDK.
//!
//! The only application glue is [`CsvSession`], which routes through the
//! unchanged [`RequestRouter`] and releases the backend in `close`. All
//! transport concerns — TLS, token/mTLS authentication, one session per
//! channel, cancel interception, the 64 MiB bound, and the idle close — belong
//! to the SDK.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use flex_odbc_proto::Request;
use flex_odbc_server::{
    AuthToken, CancelToken, DEFAULT_CALL_TIMEOUT, DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
    DEFAULT_CONNECTED_IDLE_TIMEOUT, DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
    DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS,
    DEFAULT_TCP_KEEPALIVE, LaunchMaterial, ServerConfig, ServerError, SessionFactory,
    SessionHandler, SessionReply, TlsIdentity, bind,
};

use crate::backend::{Backend, CsvBackend};
use crate::controller::RequestRouter;
use crate::model::CancelFlag;

const DEFAULT_BIND: &str = "127.0.0.1:8443";
const DEFAULT_IDLE_TIMEOUT_MS: u64 = 300_000;

/// The parsed command line.
#[derive(Debug)]
pub(crate) struct Options {
    pub(crate) bind: SocketAddr,
    pub(crate) tls_cert: Option<PathBuf>,
    pub(crate) tls_key: Option<PathBuf>,
    pub(crate) client_ca: Option<PathBuf>,
    pub(crate) token_file: Option<PathBuf>,
    pub(crate) idle_timeout_ms: u64,
    pub(crate) principal: String,
    pub(crate) launch_material_stdin: bool,
}

/// Serve the sample over gRPC until the process ends.
pub(crate) fn run(args: &[String]) -> io::Result<()> {
    let options = parse_args(args).map_err(|error| usage(&error))?;

    let config = if options.launch_material_stdin {
        let LaunchMaterial { tls, token } =
            LaunchMaterial::read_stdin().map_err(|error| server_usage(&error))?;
        ServerConfig {
            bind: options.bind,
            tls,
            token: Some(token),
            idle_timeout: Duration::from_millis(options.idle_timeout_ms),
            principal: options.principal,
            policy: None,
            advertise_cancel: true,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_concurrent_streams: DEFAULT_MAX_CONCURRENT_STREAMS,
            concurrency_limit_per_connection: DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
            tcp_keepalive: DEFAULT_TCP_KEEPALIVE,
            http2_keepalive_interval: DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
            connected_idle_timeout: DEFAULT_CONNECTED_IDLE_TIMEOUT,
            call_timeout: DEFAULT_CALL_TIMEOUT,
        }
    } else {
        let Some(cert_path) = options.tls_cert.as_deref() else {
            return Err(usage("--tls-cert is required"));
        };
        let Some(key_path) = options.tls_key.as_deref() else {
            return Err(usage("--tls-key is required"));
        };
        let cert_pem = read_file(cert_path)?;
        let key_pem = read_file(key_path)?;
        let client_ca_pem = match &options.client_ca {
            Some(path) => Some(read_file(path)?),
            None => None,
        };
        let token = match &options.token_file {
            Some(path) => {
                let bytes = read_file(path)?;
                Some(AuthToken::from_first_line(&bytes).map_err(|error| server_usage(&error))?)
            }
            None => None,
        };
        ServerConfig {
            bind: options.bind,
            tls: TlsIdentity {
                cert_pem,
                key_pem,
                client_ca_pem,
            },
            token,
            idle_timeout: Duration::from_millis(options.idle_timeout_ms),
            principal: options.principal,
            policy: None,
            advertise_cancel: true,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_concurrent_streams: DEFAULT_MAX_CONCURRENT_STREAMS,
            concurrency_limit_per_connection: DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
            tcp_keepalive: DEFAULT_TCP_KEEPALIVE,
            http2_keepalive_interval: DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
            connected_idle_timeout: DEFAULT_CONNECTED_IDLE_TIMEOUT,
            call_timeout: DEFAULT_CALL_TIMEOUT,
        }
    };

    let bound = bind(config, CsvSessionFactory::new()).map_err(|error| server_usage(&error))?;
    eprintln!("rust-sidecar: grpc listening on {}", bound.local_addr());
    bound.serve_blocking().map_err(|error| server_usage(&error))
}

fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("could not read {}: {error}", path.display()),
        )
    })
}

fn usage(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{message}\n{}", USAGE))
}

fn server_usage(error: &ServerError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
}

const USAGE: &str = "\
usage: rust-sidecar --tls-cert <PEM> --tls-key <PEM>
           [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
           [--idle-timeout-ms <N>] [--principal <NAME>]
       rust-sidecar --launch-material-stdin [--bind <ADDR>]
           [--idle-timeout-ms <N>] [--principal <NAME>]";

const VALUE_FLAGS: [&str; 7] = [
    "--tls-cert",
    "--tls-key",
    "--client-ca",
    "--token-file",
    "--bind",
    "--idle-timeout-ms",
    "--principal",
];

/// Parse the server flags. Paths are not read here; [`run`] reads them.
pub(crate) fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut bind: Option<SocketAddr> = None;
    let mut tls_cert: Option<PathBuf> = None;
    let mut tls_key: Option<PathBuf> = None;
    let mut client_ca: Option<PathBuf> = None;
    let mut token_file: Option<PathBuf> = None;
    let mut idle_timeout_ms = DEFAULT_IDLE_TIMEOUT_MS;
    let mut principal = "sidecar".to_owned();
    let mut launch_material_stdin = false;

    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        if flag == "--launch-material-stdin" {
            launch_material_stdin = true;
            index += 1;
            continue;
        }
        if !VALUE_FLAGS.contains(&flag) {
            return Err(format!("unknown flag: {flag}"));
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag {
            "--tls-cert" => tls_cert = Some(PathBuf::from(value)),
            "--tls-key" => tls_key = Some(PathBuf::from(value)),
            "--client-ca" => client_ca = Some(PathBuf::from(value)),
            "--token-file" => token_file = Some(PathBuf::from(value)),
            "--bind" => {
                bind = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid --bind address: {value}"))?,
                );
            }
            "--idle-timeout-ms" => {
                idle_timeout_ms = value
                    .parse()
                    .map_err(|_| format!("invalid --idle-timeout-ms value: {value}"))?;
            }
            "--principal" => principal = value.clone(),
            other => return Err(format!("unknown flag: {other}")),
        }
        index += 2;
    }

    if launch_material_stdin {
        let conflicting = [
            ("--tls-cert", tls_cert.is_some()),
            ("--tls-key", tls_key.is_some()),
            ("--token-file", token_file.is_some()),
            ("--client-ca", client_ca.is_some()),
        ];
        if let Some((flag, _)) = conflicting.iter().find(|(_, present)| *present) {
            return Err(format!(
                "--launch-material-stdin cannot be combined with {flag}"
            ));
        }
    } else {
        if tls_cert.is_none() {
            return Err("--tls-cert is required".to_owned());
        }
        if tls_key.is_none() {
            return Err("--tls-key is required".to_owned());
        }
        if client_ca.is_none() && token_file.is_none() {
            return Err("at least one of --client-ca or --token-file is required".to_owned());
        }
    }

    Ok(Options {
        bind: match bind {
            Some(bind) => bind,
            None => DEFAULT_BIND
                .parse()
                .map_err(|error| format!("invalid default bind address: {error}"))?,
        },
        tls_cert,
        tls_key,
        client_ca,
        token_file,
        idle_timeout_ms,
        principal,
        launch_material_stdin,
    })
}

/// One channel's application session.
pub(crate) struct CsvSession {
    backend: CsvBackend,
}

impl CsvSession {
    fn route(&mut self, request: Request, cancel: CancelFlag) -> SessionReply {
        let routed = RequestRouter::route(request, &mut self.backend, cancel);
        SessionReply {
            response: routed.response,
            close: routed.close,
        }
    }
}

impl SessionHandler for CsvSession {
    fn call(&mut self, request: Request, token: CancelToken) -> SessionReply {
        self.route(request, CancelFlag::new(std::sync::Arc::new(token)))
    }

    fn connected_count(&self) -> usize {
        self.backend.connected_count()
    }

    fn close(&mut self) {
        self.backend.free_env();
    }
}

/// Loads the fixture data per accepted channel.
pub(crate) struct CsvSessionFactory {
    data_dir: Option<PathBuf>,
}

impl CsvSessionFactory {
    pub(crate) fn new() -> Self {
        Self { data_dir: None }
    }

    #[cfg(test)]
    fn from_dir(dir: PathBuf) -> Self {
        Self {
            data_dir: Some(dir),
        }
    }

    fn load(&self) -> Result<CsvBackend, String> {
        match &self.data_dir {
            Some(dir) => CsvBackend::load_from(dir),
            None => CsvBackend::load(),
        }
    }
}

impl SessionFactory for CsvSessionFactory {
    type Session = CsvSession;

    fn create(&self) -> Result<CsvSession, String> {
        Ok(CsvSession {
            backend: self.load()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
    use flex_odbc_proto::tonic::Request as TonicRequest;
    use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response, request, response};
    use flex_odbc_server::{
        AuthToken, BoundServer, CancelToken, DEFAULT_CALL_TIMEOUT,
        DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION, DEFAULT_CONNECTED_IDLE_TIMEOUT,
        DEFAULT_HTTP2_KEEPALIVE_INTERVAL, DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
        DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS, DEFAULT_TCP_KEEPALIVE,
        ServerConfig, SessionFactory, SessionHandler, TlsIdentity, bind,
    };

    use super::{CsvSessionFactory, Options, parse_args};

    const WAIT: Duration = Duration::from_secs(2);
    const TOKEN: &str = "sample-token";

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data")
    }

    fn session() -> super::CsvSession {
        CsvSessionFactory::from_dir(data_dir())
            .create()
            .expect("the fixture data loads")
    }

    fn request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: 1,
            request_id,
            body: Some(body),
        }
    }

    fn operation(response: &Response) -> &OperationResponse {
        match &response.body {
            Some(response::Body::Operation(operation)) => operation,
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    fn hello_response(response: &Response) -> &HelloResponse {
        match &response.body {
            Some(response::Body::Hello(hello)) => hello,
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn grpc_session_routes_hello_alloc_env_and_free_env() {
        let mut session = session();

        let hello = session.call(
            request(1, request::Body::Hello(Default::default())),
            CancelToken::default(),
        );
        assert!(!hello.close);
        assert_eq!(hello.response.request_id, 1);
        let hello = hello_response(&hello.response);
        assert_eq!(hello.implementation, "rust-sidecar");
        assert!(
            hello.supports_cancel,
            "the backend observes the per-call token"
        );
        assert!(
            hello.supports_type_info,
            "the backend serves the type-info catalog"
        );

        let alloc_env = session.call(
            request(2, request::Body::AllocEnv(Default::default())),
            CancelToken::default(),
        );
        assert!(operation(&alloc_env.response).success);

        let alloc_connect = session.call(
            request(3, request::Body::AllocConnect(Default::default())),
            CancelToken::default(),
        );
        let connection_id = operation(&alloc_connect.response).connection_id;
        assert!(operation(&alloc_connect.response).success);
        assert_ne!(connection_id, 0);

        let connect = session.call(
            request(
                4,
                request::Body::Connect(flex_odbc_proto::ConnectRequest {
                    connection_string: "DSN=mock".to_owned(),
                    connection_id,
                    auth: None,
                }),
            ),
            CancelToken::default(),
        );
        assert!(operation(&connect.response).success);

        let free_env = session.call(
            request(5, request::Body::FreeEnv(Default::default())),
            CancelToken::default(),
        );
        assert!(free_env.close, "free_env ends the session");
        assert!(operation(&free_env.response).success);

        session.close();
    }

    #[test]
    fn grpc_flag_parsing_requires_tls_and_a_credential() {
        let args = |items: &[&str]| -> Vec<String> {
            items.iter().map(|item| (*item).to_owned()).collect()
        };

        assert!(parse_args(&args(&[])).is_err(), "no cert/key");
        assert!(
            parse_args(&args(&["--tls-cert", "cert.pem", "--tls-key", "key.pem"])).is_err(),
            "no credential"
        );
        assert!(
            parse_args(&args(&[
                "--tls-cert",
                "cert.pem",
                "--tls-key",
                "key.pem",
                "--unknown",
                "value"
            ]))
            .is_err(),
            "unknown flag"
        );
        assert!(parse_args(&args(&["--tls-cert"])).is_err(), "missing value");
        assert!(
            parse_args(&args(&[
                "--grpc",
                "--tls-cert",
                "cert.pem",
                "--tls-key",
                "key.pem",
                "--token-file",
                "token"
            ]))
            .is_err(),
            "the retired --grpc flag is rejected"
        );

        let parsed = parse_args(&args(&[
            "--tls-cert",
            "cert.pem",
            "--tls-key",
            "key.pem",
            "--bind",
            "127.0.0.1:0",
            "--client-ca",
            "ca.pem",
            "--token-file",
            "token",
            "--idle-timeout-ms",
            "1234",
            "--principal",
            "service-a",
        ]))
        .expect("the documented full form parses");
        let Options {
            bind,
            tls_cert,
            tls_key,
            client_ca,
            token_file,
            idle_timeout_ms,
            principal,
            launch_material_stdin,
        } = parsed;
        assert_eq!(bind.port(), 0);
        assert_eq!(bind.ip().to_string(), "127.0.0.1");
        assert_eq!(tls_cert.as_deref(), Some(Path::new("cert.pem")));
        assert_eq!(tls_key.as_deref(), Some(Path::new("key.pem")));
        assert!(client_ca.is_some());
        assert!(token_file.is_some());
        assert_eq!(idle_timeout_ms, 1234);
        assert_eq!(principal, "service-a");
        assert!(!launch_material_stdin);

        let launched = parse_args(&args(&["--launch-material-stdin"]))
            .expect("the bare flag needs no file flags");
        assert!(launched.launch_material_stdin);
        assert!(launched.tls_cert.is_none());
        assert!(launched.tls_key.is_none());
        assert!(launched.client_ca.is_none());
        assert!(launched.token_file.is_none());
        assert_eq!(launched.bind.port(), 8443);

        let combined = parse_args(&args(&[
            "--launch-material-stdin",
            "--tls-cert",
            "cert.pem",
        ]))
        .expect_err("the combination is a usage error");
        assert!(combined.contains("--launch-material-stdin"));
        assert!(combined.contains("cannot be combined"));
    }

    fn mint(names: &[&str]) -> (String, String) {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(names).expect("mint the test certificate");
        (cert.pem(), signing_key.serialize_pem())
    }

    fn with_server<F, R>(bound: &BoundServer, run: F) -> R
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
            let result = run(addr);
            shutdown_tx.send(()).unwrap_or(());
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => panic!("serve failed: {error}"),
                Err(_) => panic!("the server thread panicked"),
            }
            result
        })
    }

    async fn connect(addr: SocketAddr, cert_pem: &str) -> SidecarClient<Channel> {
        let tls = ClientTlsConfig::new()
            .ca_certificate(Certificate::from_pem(cert_pem))
            .domain_name("localhost");
        let endpoint = Endpoint::from_shared(format!("https://127.0.0.1:{}", addr.port()))
            .expect("endpoint")
            .connect_timeout(WAIT)
            .tls_config(tls)
            .expect("client TLS");
        SidecarClient::new(endpoint.connect().await.expect("client connects"))
    }

    fn with_token(request: TonicRequest<Request>) -> TonicRequest<Request> {
        let mut request = request;
        request.metadata_mut().insert(
            "authorization",
            format!("Bearer {TOKEN}").parse().expect("ASCII metadata"),
        );
        request
    }

    async fn call(
        client: &mut SidecarClient<Channel>,
        request: Request,
    ) -> Result<Response, flex_odbc_proto::tonic::Status> {
        client
            .call(with_token(TonicRequest::new(request)))
            .await
            .map(|response| response.into_inner())
    }

    #[test]
    fn grpc_end_to_end_serves_the_sample_over_tls() {
        let (cert_pem, key_pem) = mint(&["localhost", "127.0.0.1"]);
        let config = ServerConfig {
            bind: "127.0.0.1:0".parse().expect("loopback address"),
            tls: TlsIdentity {
                cert_pem: cert_pem.clone().into_bytes(),
                key_pem: key_pem.into_bytes(),
                client_ca_pem: None,
            },
            token: Some(AuthToken::new(TOKEN)),
            idle_timeout: Duration::ZERO,
            principal: "sidecar".to_owned(),
            policy: None,
            advertise_cancel: true,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_concurrent_streams: DEFAULT_MAX_CONCURRENT_STREAMS,
            concurrency_limit_per_connection: DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
            tcp_keepalive: DEFAULT_TCP_KEEPALIVE,
            http2_keepalive_interval: DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
            connected_idle_timeout: DEFAULT_CONNECTED_IDLE_TIMEOUT,
            call_timeout: DEFAULT_CALL_TIMEOUT,
        };
        let bound = bind(config, CsvSessionFactory::from_dir(data_dir())).expect("bind");

        with_server(&bound, |addr| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("client runtime")
                .block_on(async {
                    let mut client = connect(addr, &cert_pem).await;

                    let hello = call(
                        &mut client,
                        request(1, request::Body::Hello(Default::default())),
                    )
                    .await
                    .expect("hello");
                    let hello = hello_response(&hello);
                    assert_eq!(hello.implementation, "rust-sidecar");
                    assert!(hello.supports_cancel, "the SDK advertises cancel");

                    let alloc_env = call(
                        &mut client,
                        request(2, request::Body::AllocEnv(Default::default())),
                    )
                    .await
                    .expect("alloc_env");
                    assert!(operation(&alloc_env).success);

                    let free_env = call(
                        &mut client,
                        request(3, request::Body::FreeEnv(Default::default())),
                    )
                    .await
                    .expect("free_env");
                    assert!(operation(&free_env).success);
                    assert_eq!(bound.live_connections(), 1);

                    drop(client);
                    let deadline = Instant::now() + WAIT;
                    while bound.live_connections() != 0 && Instant::now() < deadline {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    assert_eq!(bound.live_connections(), 0, "the channel closed");
                });
        });
    }
}
