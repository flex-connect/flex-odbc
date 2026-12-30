//! End-to-end gRPC conformance helpers.
//!
//! The tiers run the Rust server SDK in-process on a real loopback listener,
//! mint their TLS material with `rcgen`, and install a `GrpcConfig`
//! environment guard. The same `DriverApi` and lifecycle body then run
//! unchanged over the remote transport.
//!
//! Two handler kinds cover the matrix: a CSV session that routes through the
//! Rust starter's `Router`/`CsvBackend` (one all-types query plus the
//! declared `HYC00` gaps), and a stub that answers canned replies and injects
//! delay, block, mismatched-id, wrong-body, and oversize faults.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Certificate, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{
    AttributeResponse, DescribeParamResponse, HelloRequest, HelloResponse, OperationResponse,
    ParameterMetadata, Request, Response, request, response,
};
use flex_odbc_rust_sample::{CsvBackend, router};
use flex_odbc_server::{
    AuthToken, BoundServer, CancelToken, DEFAULT_CALL_TIMEOUT,
    DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION, DEFAULT_CONNECTED_IDLE_TIMEOUT,
    DEFAULT_HTTP2_KEEPALIVE_INTERVAL, DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
    DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS, DEFAULT_TCP_KEEPALIVE,
    MAX_MESSAGE_SIZE, Router, ServerConfig, ServerError, SessionFactory, SessionHandler,
    SessionReply, TlsIdentity, bind,
};
use flex_odbc_test_support::{
    DllTrustRootsGuard, DriverConfigFixture, EnvGuard, GrpcCommandServer,
};

use crate::query_baselines::data_dir;
use crate::{
    ConnectionStrings, DEFAULT_LIFECYCLE_CONNECTION_STRING, DriverApi, DriverMode, Expectations,
    LifecycleConfig, UserDsnFixture, UserDsnSeed, function_baseline_replay, function_baselines,
    is_bundled_mock_sidecar, parameter_baseline_replay, parameter_baselines, query_baseline_replay,
    query_baselines, run_ok_path,
};

/// The protocol version the envelope carries (ADR 0007; no bump for gRPC).
const PROTOCOL_VERSION: u32 = 1;

/// Bound on every test wait, so a regression fails instead of hanging.
pub const WAIT: Duration = Duration::from_secs(10);

const LOOPBACK_TOKEN: &str = "grpc-conformance-token";

// -------------------------------------------------------------------------
// PKI
// -------------------------------------------------------------------------

/// Freshly minted PEM material for one test run. Nothing is checked in.
pub struct Pki {
    pub server_cert: String,
    pub server_key: String,
    pub client_cert: String,
    pub client_key: String,
}

impl Pki {
    /// A server leaf with the SANs the tests use (`localhost`, `127.0.0.1`)
    /// and a client leaf. The server trusts the client leaf as its client CA
    /// when mutual TLS is selected.
    pub fn generate() -> Self {
        let (server_cert, server_key) = mint(&["localhost", "127.0.0.1"]);
        let (client_cert, client_key) = mint(&["localhost"]);
        Self {
            server_cert,
            server_key,
            client_cert,
            client_key,
        }
    }
}

// Test fixture setup: a certificate failure means the test environment is
// broken, so panicking is the intended report.
#[allow(clippy::expect_used)]
fn mint(names: &[&str]) -> (String, String) {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(names).expect("mint the test certificate");
    (cert.pem(), signing_key.serialize_pem())
}

// -------------------------------------------------------------------------
// Config guard
// -------------------------------------------------------------------------

/// The optional credentials and tuning a `GrpcConfig` writes.
pub struct GrpcConfigOptions<'a> {
    /// The server certificate the host trusts.
    pub ca_pem: &'a str,
    /// A bearer token written to a file and presented on every call.
    pub token: Option<&'a str>,
    /// A client certificate and key for mutual TLS.
    pub client: Option<(&'a str, &'a str)>,
}

/// A temporary driver key, PEM files, and token file, plus the process-global
/// `FLEX_ODBC_SAMPLE_DATA` guard and the test trust roots.
pub struct GrpcConfig {
    _env: EnvGuard,
    _config: DriverConfigFixture,
    // The linked SDK reads the in-process seam.
    _roots: TrustRootsGuard,
    // A separate DLL needs its own exported seam; absent for the linked SDK.
    _dll_roots: Option<DllTrustRootsGuard>,
    connection_string: String,
}

impl GrpcConfig {
    // Test fixture setup: a trust-root failure means the test environment is
    // broken, so panicking is the intended report.
    #[allow(clippy::expect_used)]
    pub fn new(endpoint: SocketAddr, options: GrpcConfigOptions<'_>) -> Self {
        let roots = TrustRootsGuard::install(options.ca_pem.as_bytes())
            .expect("install the in-process test trust roots");
        Self::build(endpoint, options, roots, None)
    }

    /// Like [`new`](Self::new), but inject into `mode`'s driver as well.
    ///
    /// A linked SDK reads the in-process seam; a DLL must export the
    /// `test-trust-roots` seam, and a DLL without it is an explicit error.
    pub fn for_mode(
        mode: &DriverMode,
        endpoint: SocketAddr,
        options: GrpcConfigOptions<'_>,
    ) -> Result<Self, String> {
        let roots = TrustRootsGuard::install(options.ca_pem.as_bytes())
            .map_err(|error| format!("install the in-process test trust roots: {error}"))?;
        let dll_roots = match mode {
            DriverMode::Library => None,
            DriverMode::Dll(path) => Some(DllTrustRootsGuard::install_for(
                path,
                options.ca_pem.as_bytes(),
            )?),
        };
        Ok(Self::build(endpoint, options, roots, dll_roots))
    }

    /// Write an additional driver-key value before the environment is
    /// allocated (for example `TransportIdleTimeoutMs`). Empty values count as
    /// absent, matching production discovery.
    pub fn set(&self, name: &str, value: &str) {
        self._config.set(name, value);
    }

    /// Set the lifecycle connection string.
    pub fn set_connection_string(&mut self, value: &str) {
        self.connection_string = value.to_owned();
    }

    // The options struct is a small Copy bundle; taking it by value keeps the
    // public constructors ergonomic.
    #[allow(clippy::needless_pass_by_value)]
    fn build(
        endpoint: SocketAddr,
        options: GrpcConfigOptions<'_>,
        roots: TrustRootsGuard,
        dll_roots: Option<DllTrustRootsGuard>,
    ) -> Self {
        let config = DriverConfigFixture::new();
        config.set("ProtocolType", "protobuf");
        config.set(
            "TransportEndpoint",
            &format!("https://127.0.0.1:{}", endpoint.port()),
        );
        config.set("TransportTlsServerName", "localhost");
        if let Some(token) = options.token {
            let path = write(config.dir(), "token", format!("{token}\n").as_bytes());
            config.set("TransportTokenFile", &path.display().to_string());
        }
        if let Some((cert, key)) = options.client {
            let cert_path = write(config.dir(), "client.pem", cert.as_bytes());
            let key_path = write(config.dir(), "client-key.pem", key.as_bytes());
            config.set("TransportTlsCert", &cert_path.display().to_string());
            config.set("TransportTlsKey", &key_path.display().to_string());
        }

        let env = EnvGuard::new();
        env.set(crate::SAMPLE_DATA_ENV, data_dir());

        Self {
            _env: env,
            _config: config,
            _roots: roots,
            _dll_roots: dll_roots,
            connection_string: DEFAULT_LIFECYCLE_CONNECTION_STRING.to_owned(),
        }
    }
}

impl LifecycleConfig for GrpcConfig {
    fn connection_string(&self) -> &str {
        &self.connection_string
    }

    fn read_pid(&self) -> u32 {
        0
    }

    fn reported(&self) -> String {
        String::new()
    }
}

// Test fixture setup: a write failure means the test environment is broken,
// so panicking is the intended report.
#[allow(clippy::expect_used)]
fn write(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).expect("write test material");
    path
}

// -------------------------------------------------------------------------
// In-process server
// -------------------------------------------------------------------------

/// A TLS listener served on a scoped thread, with a graceful stop that joins.
pub struct GrpcServer {
    bound: Arc<BoundServer>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<Result<(), ServerError>>>,
}

impl GrpcServer {
    // Test fixture setup: a bind or thread failure means the test environment
    // is broken, so panicking is the intended report.
    #[allow(clippy::expect_used)]
    pub fn start(config: ServerConfig, factory: impl SessionFactory) -> Self {
        let bound = Arc::new(bind(config, factory).expect("bind the in-process server"));
        let serving = Arc::clone(&bound);
        let (shutdown, receiver) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name("grpc-conformance-server".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("server runtime");
                runtime.block_on(serving.serve(async move {
                    receiver.await.unwrap_or(());
                }))
            })
            .expect("spawn the server thread");
        Self {
            bound,
            shutdown: Some(shutdown),
            thread: Some(thread),
        }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.bound.local_addr()
    }

    /// Accepted channels that are still open.
    pub fn live_connections(&self) -> usize {
        self.bound.live_connections()
    }

    /// Signal shutdown and join the serve thread.
    // A failed in-process server is a test failure, so panicking is the
    // intended report.
    #[allow(clippy::panic)]
    pub fn stop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            shutdown.send(()).unwrap_or(());
        }
        if let Some(thread) = self.thread.take() {
            match thread.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => panic!("the in-process server failed: {error}"),
                Err(_) => panic!("the in-process server thread panicked"),
            }
        }
    }
}

impl Drop for GrpcServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A validated TLS server configuration on an ephemeral loopback port.
// The loopback literal is a compile-time constant, so the parse cannot fail.
#[allow(clippy::expect_used)]
pub fn server_config(pki: &Pki, token: Option<&str>, client_ca_pem: Option<&str>) -> ServerConfig {
    ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: TlsIdentity {
            cert_pem: pki.server_cert.clone().into_bytes(),
            key_pem: pki.server_key.clone().into_bytes(),
            client_ca_pem: client_ca_pem.map(|pem| pem.as_bytes().to_vec()),
        },
        token: token.map(AuthToken::new),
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
    }
}

/// Start a CSV-backed server: one `CsvBackend` per channel, routed through the
/// sample's `Router`, released on `free_env`/channel close.
pub fn start_csv_server(pki: &Pki, token: Option<&str>, client_ca_pem: Option<&str>) -> GrpcServer {
    GrpcServer::start(server_config(pki, token, client_ca_pem), CsvSessionFactory)
}

pub struct CsvSessionFactory;

impl SessionFactory for CsvSessionFactory {
    type Session = Router;

    fn create(&self) -> Result<Router, String> {
        router(CsvBackend::load()?).map_err(|error| error.to_string())
    }
}

/// Wait (bounded) for the server's live-connection count to reach `expected`.
pub fn wait_for_live(server: &GrpcServer, expected: usize) {
    let deadline = Instant::now() + WAIT;
    while server.live_connections() != expected && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        server.live_connections(),
        expected,
        "the server should have {expected} live connection(s)"
    );
}

// -------------------------------------------------------------------------
// Stub sessions
// -------------------------------------------------------------------------

/// The envelope calls a stub mode can target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StubCall {
    Hello,
    AllocEnv,
    AllocConnect,
    Connect,
    Disconnect,
    FreeConnect,
    ExecDirect,
    Execute,
    Prepare,
    DescribeParam,
    Fetch,
    SetAttribute,
    FreeEnv,
}

impl StubCall {
    fn of(body: &Option<request::Body>) -> Option<Self> {
        Some(match body {
            Some(request::Body::Hello(_)) => Self::Hello,
            Some(request::Body::AllocEnv(_)) => Self::AllocEnv,
            Some(request::Body::AllocConnect(_)) => Self::AllocConnect,
            Some(request::Body::Connect(_)) => Self::Connect,
            Some(request::Body::Disconnect(_)) => Self::Disconnect,
            Some(request::Body::FreeConnect(_)) => Self::FreeConnect,
            Some(request::Body::ExecDirect(_)) => Self::ExecDirect,
            Some(request::Body::Execute(_)) => Self::Execute,
            Some(request::Body::Prepare(_)) => Self::Prepare,
            Some(request::Body::DescribeParam(_)) => Self::DescribeParam,
            Some(request::Body::Fetch(_)) => Self::Fetch,
            Some(request::Body::SetAttribute(_)) => Self::SetAttribute,
            Some(request::Body::FreeEnv(_)) => Self::FreeEnv,
            _ => return None,
        })
    }
}

enum StubAction {
    Delay {
        target: StubCall,
        duration: Duration,
        completed: std::sync::mpsc::Sender<()>,
    },
    Block {
        target: StubCall,
        started: std::sync::mpsc::Sender<()>,
        release: Receiver<()>,
    },
    MismatchedId {
        target: StubCall,
    },
    WrongBody {
        target: StubCall,
    },
    Oversize {
        target: StubCall,
    },
    Panic {
        target: StubCall,
    },
}

impl StubAction {
    fn target(&self) -> StubCall {
        match self {
            Self::Delay { target, .. }
            | Self::Block { target, .. }
            | Self::MismatchedId { target }
            | Self::WrongBody { target }
            | Self::Oversize { target }
            | Self::Panic { target } => *target,
        }
    }
}

struct StubState {
    action: Mutex<Option<StubAction>>,
    /// A canned `ExecDirect`/`Execute` reply, so a page or result can follow.
    operation_result: Option<OperationResponse>,
    /// How many `DescribeParam` calls the stub answered.
    describe_param_calls: Arc<AtomicUsize>,
}

impl StubState {
    fn new(action: Option<StubAction>, operation_result: Option<OperationResponse>) -> Self {
        Self {
            action: Mutex::new(action),
            operation_result,
            describe_param_calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn take(&self, call: StubCall) -> Option<StubAction> {
        let mut action = self
            .action
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if action
            .as_ref()
            .is_some_and(|action| action.target() == call)
        {
            action.take()
        } else {
            None
        }
    }
}

/// A session factory whose replies are canned; at most one injected fault.
pub struct StubFactory {
    state: Arc<StubState>,
}

impl StubFactory {
    pub fn ok() -> Self {
        Self::with_action(None)
    }

    fn with_action(action: Option<StubAction>) -> Self {
        Self {
            state: Arc::new(StubState::new(action, None)),
        }
    }

    /// Hold the first matching call for `duration`, then report completion.
    pub fn delay_first(target: StubCall, duration: Duration) -> (Self, DelayControl) {
        let (completed_tx, completed_rx) = std::sync::mpsc::channel();
        let factory = Self::with_action(Some(StubAction::Delay {
            target,
            duration,
            completed: completed_tx,
        }));
        (
            factory,
            DelayControl {
                completed: completed_rx,
            },
        )
    }

    /// Hold the first matching call until the control releases it.
    pub fn block_until_released(target: StubCall) -> (Self, BlockControl) {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let factory = Self::with_action(Some(StubAction::Block {
            target,
            started: started_tx,
            release: release_rx,
        }));
        (
            factory,
            BlockControl {
                started: started_rx,
                release: Some(release_tx),
            },
        )
    }

    /// Answer `ExecDirect` and `Execute` with `operation` and every other call
    /// with the default success reply.
    pub fn exec_direct_operation(operation: OperationResponse) -> Self {
        Self {
            state: Arc::new(StubState::new(None, Some(operation))),
        }
    }

    /// A handle that observes how many `DescribeParam` calls the stub answers.
    pub fn describe_param_counter(&self) -> StubDescribeParamCounter {
        StubDescribeParamCounter {
            calls: Arc::clone(&self.state.describe_param_calls),
        }
    }

    /// Answer `ExecDirect` with a `has_more` page, then hold the first `Fetch`
    /// until the control releases it.
    pub fn page_before_blocked_fetch(
        result: flex_odbc_proto::Result,
        page: flex_odbc_proto::Page,
    ) -> (Self, BlockControl) {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let factory = Self {
            state: Arc::new(StubState::new(
                Some(StubAction::Block {
                    target: StubCall::Fetch,
                    started: started_tx,
                    release: release_rx,
                }),
                Some(OperationResponse {
                    success: true,
                    result: Some(result),
                    page: Some(page),
                    ..Default::default()
                }),
            )),
        };
        (
            factory,
            BlockControl {
                started: started_rx,
                release: Some(release_tx),
            },
        )
    }

    /// Answer the first matching call with a different request id.
    pub fn mismatched_request_id(target: StubCall) -> Self {
        Self::with_action(Some(StubAction::MismatchedId { target }))
    }

    /// Answer the first matching call with an unrelated body.
    pub fn wrong_body(target: StubCall) -> Self {
        Self::with_action(Some(StubAction::WrongBody { target }))
    }

    /// Answer the first matching call with a reply over the 64 MiB bound.
    pub fn oversize_reply(target: StubCall) -> Self {
        Self::with_action(Some(StubAction::Oversize { target }))
    }

    /// Panic the first matching call's handler; the server catches the unwind
    /// and answers the pinned `internal("sidecar handler panicked")` status.
    pub fn panic(target: StubCall) -> Self {
        Self::with_action(Some(StubAction::Panic { target }))
    }
}

impl SessionFactory for StubFactory {
    type Session = StubSession;

    fn create(&self) -> Result<StubSession, String> {
        Ok(StubSession {
            state: Arc::clone(&self.state),
        })
    }
}

/// An observable count of the stub's `DescribeParam` replies.
pub struct StubDescribeParamCounter {
    calls: Arc<AtomicUsize>,
}

impl StubDescribeParamCounter {
    pub fn count(&self) -> usize {
        self.calls.load(Ordering::Acquire)
    }
}

pub struct StubSession {
    state: Arc<StubState>,
}

impl SessionHandler for StubSession {
    // `StubAction::Panic` deliberately panics to exercise the server's panic
    // containment.
    #[allow(clippy::panic)]
    fn call(&mut self, request: Request, _token: CancelToken) -> SessionReply {
        let call = StubCall::of(&request.body);
        let action = call.and_then(|call| self.state.take(call));
        if call == Some(StubCall::DescribeParam) {
            self.state
                .describe_param_calls
                .fetch_add(1, Ordering::AcqRel);
        }

        let mut request_id = request.request_id;
        let mut body = match call {
            Some(StubCall::Hello) => response::Body::Hello(HelloResponse {
                version: PROTOCOL_VERSION,
                implementation: "stub".to_owned(),
                // The server SDK advertises cancel on the hello reply.
                supports_cancel: true,
                supports_auth_material: false,
                supports_auth_config: false,
                supports_static_cursor: false,
                supports_auth_refresh: false,
                supports_output_parameters: false,
                supports_integrated_auth: false,
                supports_certificate_auth: false,
                supports_bookmarks: false,
                supports_set_pos: false,
                supports_bulk_operations: false,
                supports_enumeration: false,
                supports_wide_decimal: false,
                supports_raw_sql: false,
                supports_type_info: false,
                supports_txn_capable: false,
                supports_get_info_advertisement: false,
                supports_parameter_arrays: false,
                supports_transactions: false,
                supports_user_name: false,
                supports_browse_connect: false,
                get_info_values: Vec::new(),
                unimplemented_functions: Vec::new(),
            }),
            Some(StubCall::AllocConnect) => response::Body::Operation(OperationResponse {
                success: true,
                connection_id: 1,
                ..Default::default()
            }),
            Some(StubCall::ExecDirect) => match &self.state.operation_result {
                Some(operation) => response::Body::Operation(operation.clone()),
                None => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
            },
            Some(StubCall::Execute) => match &self.state.operation_result {
                Some(operation) => response::Body::Operation(operation.clone()),
                None => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
            },
            Some(StubCall::Prepare) => response::Body::Operation(OperationResponse {
                success: true,
                result: Some(flex_odbc_proto::Result {
                    columns: Vec::new(),
                }),
                ..Default::default()
            }),
            Some(StubCall::DescribeParam) => {
                let parameter_number = match &request.body {
                    Some(request::Body::DescribeParam(describe)) => describe.parameter_number,
                    _ => 0,
                };
                response::Body::DescribeParam(DescribeParamResponse {
                    success: true,
                    sql_state: String::new(),
                    error_message: String::new(),
                    parameter: Some(ParameterMetadata {
                        // The same deterministic shape as the mock: parameter
                        // n is a nullable VARCHAR of size 10 * n.
                        data_type: 12,
                        column_size: 10 * u64::from(parameter_number),
                        decimal_digits: 0,
                        nullable: 1,
                    }),
                    diagnostics: Vec::new(),
                })
            }
            Some(StubCall::SetAttribute) => response::Body::Attribute(AttributeResponse {
                success: true,
                ..Default::default()
            }),
            _ => response::Body::Operation(OperationResponse {
                success: true,
                ..Default::default()
            }),
        };

        match action {
            Some(StubAction::Delay {
                duration,
                completed,
                ..
            }) => {
                std::thread::sleep(duration);
                completed.send(()).unwrap_or(());
            }
            Some(StubAction::Block {
                started, release, ..
            }) => {
                started.send(()).unwrap_or(());
                release.recv().unwrap_or(());
            }
            Some(StubAction::MismatchedId { .. }) => {
                request_id = request_id.wrapping_add(1);
            }
            Some(StubAction::WrongBody { .. }) => {
                body = response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "stub".to_owned(),
                    supports_cancel: true,
                    supports_auth_material: false,
                    supports_auth_config: false,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                    supports_output_parameters: false,
                    supports_integrated_auth: false,
                    supports_certificate_auth: false,
                    supports_bookmarks: false,
                    supports_set_pos: false,
                    supports_bulk_operations: false,
                    supports_enumeration: false,
                    supports_wide_decimal: false,
                    supports_raw_sql: false,
                    supports_type_info: false,
                    supports_txn_capable: false,
                    supports_get_info_advertisement: false,
                    supports_parameter_arrays: false,
                    supports_transactions: false,
                    supports_user_name: false,
                    supports_browse_connect: false,
                    get_info_values: Vec::new(),
                    unimplemented_functions: Vec::new(),
                });
            }
            Some(StubAction::Oversize { .. }) => {
                body = response::Body::Operation(OperationResponse {
                    success: false,
                    sql_state: "HY000".to_owned(),
                    error_message: "x".repeat(MAX_MESSAGE_SIZE + 1),
                    ..Default::default()
                });
            }
            Some(StubAction::Panic { .. }) => panic!("stub handler panicked"),
            None => {}
        }

        SessionReply {
            response: Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            },
            close: call == Some(StubCall::FreeEnv),
        }
    }
}

/// Waits for a delayed stub call to finish.
pub struct DelayControl {
    completed: Receiver<()>,
}

impl DelayControl {
    // Test helper: a missed stub call is a test failure, so panicking is the
    // intended report.
    #[allow(clippy::expect_used)]
    pub fn wait(&self) {
        self.completed
            .recv_timeout(WAIT)
            .expect("the delayed stub call does not complete");
    }
}

/// Releases a blocked stub call and waits for it to start.
pub struct BlockControl {
    started: Receiver<()>,
    release: Option<std::sync::mpsc::Sender<()>>,
}

impl BlockControl {
    // Test helper: a missed stub call is a test failure, so panicking is the
    // intended report.
    #[allow(clippy::expect_used)]
    pub fn wait_started(&self) {
        self.started
            .recv_timeout(WAIT)
            .expect("the blocked stub call does not start");
    }

    pub fn release(&mut self) {
        if let Some(release) = self.release.take() {
            release.send(()).unwrap_or(());
        }
    }
}

impl Drop for BlockControl {
    fn drop(&mut self) {
        // Do not let a panicking test leave the handler (and the server join)
        // blocked forever.
        self.release();
    }
}

// -------------------------------------------------------------------------
// Lifecycle and CLI
// -------------------------------------------------------------------------

/// Run the shared lifecycle body against a CSV server and gRPC config.
pub fn run_lifecycle(driver: &dyn DriverApi, config: &GrpcConfig) {
    run_ok_path(
        driver,
        config,
        Expectations {
            report: false,
            pidfile: false,
            mock: true,
        },
    );
}

/// Read a started sidecar's declared unimplemented functions from its own
/// hello reply, on a channel the harness owns.
///
/// The probe allocates nothing, so closing the channel leaves no state behind
/// for the waves that follow.
fn probe_declarations(server: &GrpcCommandServer) -> Result<Vec<String>, String> {
    let pem = std::fs::read(server.ca_path())
        .map_err(|error| format!("read {}: {error}", server.ca_path().display()))?;
    let token = std::fs::read_to_string(server.token_path())
        .map_err(|error| format!("read {}: {error}", server.token_path().display()))?;
    let endpoint = Endpoint::from_shared(server.endpoint())
        .map_err(|error| format!("build the hello endpoint: {error}"))?
        .tls_config(
            ClientTlsConfig::new()
                .ca_certificate(Certificate::from_pem(pem))
                .domain_name("localhost"),
        )
        .map_err(|error| format!("build the hello TLS config: {error}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("build the hello runtime: {error}"))?;
    runtime.block_on(async move {
        let mut client = SidecarClient::new(
            endpoint
                .connect()
                .await
                .map_err(|error| format!("connect the hello channel: {error}"))?,
        );
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(request::Body::Hello(HelloRequest::default())),
        };
        let mut tonic_request = flex_odbc_proto::tonic::Request::new(request);
        tonic_request.metadata_mut().insert(
            "authorization",
            format!("Bearer {}", token.trim())
                .parse()
                .map_err(|_| "the sidecar token is not valid metadata".to_owned())?,
        );
        let reply = tokio::time::timeout(WAIT, client.call(tonic_request))
            .await
            .map_err(|_| "the sidecar hello timed out".to_owned())?
            .map_err(|error| format!("the sidecar hello failed: {error}"))?
            .into_inner();
        match reply.body {
            Some(response::Body::Hello(hello)) => Ok(hello.unimplemented_functions),
            _ => Err("the sidecar answered hello with an unexpected body".to_owned()),
        }
    })
}

/// Select query cases by exact case-sensitive name, preserving fixture order.
///
/// A repeated name selects its case once. Any unmatched name is an error that
/// lists every unmatched name in argument order.
fn select_query_cases(
    path: &Path,
    case_names: &[String],
) -> Result<Vec<query_baselines::QueryCase>, String> {
    let cases = query_baselines::load_query_cases(path)
        .map_err(|error| format!("--baseline-dir {}: {error}", path.display()))?;
    if case_names.is_empty() {
        return Ok(cases);
    }
    let unknown: Vec<&str> = case_names
        .iter()
        .map(String::as_str)
        .filter(|name| !cases.iter().any(|case| case.name == *name))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "unknown query case(s): {}\n--case names must match a query case exactly (case-sensitive); --case also requires a query-bearing run",
            unknown.join(", ")
        ));
    }
    let selected: std::collections::HashSet<&str> = case_names.iter().map(String::as_str).collect();
    Ok(cases
        .into_iter()
        .filter(|case| selected.contains(case.name.as_str()))
        .collect())
}

/// Select function-baseline scenarios by exact case-sensitive name, preserving
/// fixture order.
///
/// A repeated name selects its scenario once. Any unmatched name is an error
/// that lists every unmatched name in argument order.
fn select_scenarios(
    document: function_baselines::BaselineDocument,
    scenario_names: &[String],
) -> Result<function_baselines::BaselineDocument, String> {
    if scenario_names.is_empty() {
        return Ok(document);
    }
    let unknown: Vec<&str> = scenario_names
        .iter()
        .map(String::as_str)
        .filter(|name| {
            !document
                .scenarios
                .iter()
                .any(|scenario| scenario.name == *name)
        })
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "unknown function scenario(s): {}\n--scenario names must match a function-baseline scenario exactly (case-sensitive); --scenario also requires a replay-bearing run",
            unknown.join(", ")
        ));
    }
    let selected: std::collections::HashSet<&str> =
        scenario_names.iter().map(String::as_str).collect();
    let scenarios = document
        .scenarios
        .into_iter()
        .filter(|scenario| selected.contains(scenario.name.as_str()))
        .collect();
    Ok(function_baselines::BaselineDocument {
        scenarios,
        ..document
    })
}

/// Print one coverage row per declared function, returning the stale ones.
///
/// A declared function with no observed skip is stale: it either kept working
/// or no replayed scenario exercised it. Rows are sorted by function name.
fn report_coverage(
    declared: &[String],
    summary: &function_baseline_replay::ReplaySummary,
) -> Vec<String> {
    let functions: BTreeSet<&str> = declared.iter().map(String::as_str).collect();
    let mut stale = Vec::new();
    for function in functions {
        let skipped = summary
            .skipped
            .iter()
            .filter(|skipped| skipped.call == function)
            .count();
        if skipped > 0 {
            println!("COVERAGE  {function}  not implemented ({skipped} skipped)");
        } else if summary.exercised.contains(function) {
            println!("COVERAGE  {function}  implemented");
            stale.push(format!(
                "stale declaration: {function} was declared unimplemented but kept working"
            ));
        } else {
            println!("COVERAGE  {function}  not exercised");
            stale.push(format!(
                "stale declaration: {function} was declared unimplemented but no replayed scenario exercises it"
            ));
        }
    }
    stale
}

/// The tiers selected for one CLI run, plus their name filters and connection
/// configuration.
pub struct RunSelection<'a> {
    pub replay: bool,
    pub queries: bool,
    pub parameters: bool,
    pub allow_unsupported: bool,
    pub strict_acceptance: bool,
    pub case_names: &'a [String],
    pub scenario_names: &'a [String],
    pub connections: &'a ConnectionStrings,
    pub user_dsn: Option<&'a UserDsnSeed>,
    pub baselines: &'a crate::BaselinePaths,
    pub setup_sql: Option<&'a [String]>,
    pub sidecar_env: &'a [(String, String)],
}

/// The counts the strict acceptance run derives once from the loaded fixtures.
struct StrictExpectation {
    replay_replayable: usize,
    replay_pending: usize,
    queries: usize,
    parameters: usize,
}

/// The CLI in-process path: start one CSV server, install its config, and run
/// the lifecycle and every selected tier once.
pub fn run_cli(mode: &DriverMode, selection: &RunSelection<'_>) -> Result<bool, String> {
    // Selection and unmatched-name checks precede any server start.
    let cases = if selection.queries {
        Some(select_query_cases(
            &selection.baselines.query,
            selection.case_names,
        )?)
    } else {
        None
    };
    let document = if selection.replay {
        let document =
            function_baselines::load(&selection.baselines.function).map_err(|error| {
                format!(
                    "--baseline-dir {}: {error}",
                    selection.baselines.function.display()
                )
            })?;
        Some(select_scenarios(document, selection.scenario_names)?)
    } else {
        None
    };
    let parameter_cases = if selection.parameters {
        Some(
            parameter_baselines::parameter_cases_from(&selection.baselines.parameter).map_err(
                |error| {
                    format!(
                        "--baseline-dir {}: {error}",
                        selection.baselines.parameter.display()
                    )
                },
            )?,
        )
    } else {
        None
    };
    // The in-process CSV server has no separate channel and is strict by
    // construction, so it can never declare an unimplemented function.
    if selection.allow_unsupported && selection.replay {
        return Err(
            "sidecar in-process CSV server declares no unimplemented functions; \
             --allow-unsupported is legal only for a starter"
                .to_owned(),
        );
    }
    let pki = Pki::generate();
    let server = start_csv_server(&pki, Some(LOOPBACK_TOKEN), None);
    let mut config = GrpcConfig::for_mode(
        mode,
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(LOOPBACK_TOKEN),
            client: None,
        },
    )?;
    config.set_connection_string(&selection.connections.lifecycle);
    // The config fixture owns the ODBC root, so install the user DSN after it
    // exists; it drops before the config restores the environment.
    let _user_dsn = match selection.user_dsn {
        Some(seed) => Some(UserDsnFixture::install(seed)?),
        None => None,
    };
    let driver = mode.driver()?;

    // The lifecycle is step 0 of every run, unified or tier-selected.
    let outcome = catch_unwind(AssertUnwindSafe(|| run_lifecycle(driver.as_ref(), &config)));
    let lifecycle_passed = match outcome {
        Ok(()) => {
            println!("PASS  grpc lifecycle");
            true
        }
        Err(payload) => {
            println!(
                "FAIL  grpc lifecycle\n      {}",
                panic_message(payload.as_ref())
            );
            false
        }
    };
    println!(
        "SUMMARY tier=lifecycle passed={} failed={}",
        u8::from(lifecycle_passed),
        u8::from(!lifecycle_passed)
    );
    let mut all_passed = lifecycle_passed;

    if let Some(document) = &document {
        let options = function_baseline_replay::ReplayOptions {
            allow_unsupported: false,
            declared: &[],
            connection_string: &selection.connections.replay,
        };
        let summary =
            function_baseline_replay::replay_document_with(driver.as_ref(), document, &options);
        for (name, reason) in &summary.pending {
            println!("PEND  {name}\n      {reason}");
        }
        for (name, error) in &summary.failed {
            println!("FAIL  {name}\n      {error}");
        }
        println!(
            "      {} passed, {} pending, {} failed",
            summary.passed.len(),
            summary.pending.len(),
            summary.failed.len()
        );
        println!(
            "SUMMARY tier=replay passed={} failed={} pending={} skipped=0",
            summary.passed.len(),
            summary.failed.len(),
            summary.pending.len()
        );
        all_passed &= summary.failed.is_empty();
    }
    if let Some(statements) = selection.setup_sql
        && !crate::setup_sql::run_setup_statements(
            driver.as_ref(),
            &selection.connections.queries,
            statements,
        )
    {
        return Ok(false);
    }
    if let Some(cases) = &cases {
        let outcomes = query_baseline_replay::run_query_cases_with(
            driver.as_ref(),
            cases,
            &selection.connections.queries,
        );
        let mut passed = 0;
        let mut failed = 0;
        for outcome in outcomes {
            match outcome.result {
                Ok(()) => {
                    println!("PASS  {}", outcome.name);
                    passed += 1;
                }
                Err(error) => {
                    println!("FAIL  {}\n      {error}", outcome.name);
                    failed += 1;
                }
            }
        }
        println!("      {passed} passed, {failed} failed");
        println!("SUMMARY tier=queries passed={passed} failed={failed}");
        all_passed &= failed == 0;
    }
    if let Some(cases) = &parameter_cases {
        let outcomes = parameter_baseline_replay::run_parameter_cases_with(
            driver.as_ref(),
            cases,
            &selection.connections.parameters,
        );
        let (_, failed) = print_parameter_outcomes(outcomes);
        all_passed &= failed == 0;
    }
    Ok(all_passed)
}

/// Print one parameter tier result per case and return the passed and failure
/// counts.
fn print_parameter_outcomes(
    outcomes: Vec<crate::parameter_baseline_replay::ParameterOutcome>,
) -> (usize, usize) {
    let mut passed = 0;
    let mut failed = 0;
    for outcome in outcomes {
        match outcome.result {
            Ok(()) => {
                println!("PASS  {}", outcome.name);
                passed += 1;
            }
            Err(error) => {
                println!("FAIL  {}\n      {error}", outcome.name);
                failed += 1;
            }
        }
    }
    println!("      {passed} passed, {failed} failed");
    println!("SUMMARY tier=parameters passed={passed} failed={failed}");
    (passed, failed)
}

/// A lifecycle config for a sidecar that has no report or pid file.
struct NoLifecycle<'a> {
    connection_string: &'a str,
}

impl LifecycleConfig for NoLifecycle<'_> {
    fn connection_string(&self) -> &str {
        self.connection_string
    }

    fn read_pid(&self) -> u32 {
        unreachable!("the CLI sidecar wave has no pid file")
    }

    fn reported(&self) -> String {
        unreachable!("the CLI sidecar wave has no report")
    }
}

/// Trust injection for one CLI sidecar wave: the linked SDK reads the
/// in-process seam, a separate DLL gets the same roots through its exports.
/// Both variants are held only for their `Drop`.
#[allow(dead_code)]
enum InstalledRoots {
    InProcess(TrustRootsGuard),
    Dll(DllTrustRootsGuard),
}

/// The registry key that points the driver at a started gRPC server, plus the
/// trust roots for the mode driving it.
fn grpc_registry(
    mode: &DriverMode,
    server: &GrpcCommandServer,
) -> Result<(DriverConfigFixture, InstalledRoots), String> {
    let pem = std::fs::read(server.ca_path())
        .map_err(|error| format!("read {}: {error}", server.ca_path().display()))?;
    let roots = match mode {
        DriverMode::Library => InstalledRoots::InProcess(
            TrustRootsGuard::install(&pem)
                .map_err(|error| format!("install the in-process test trust roots: {error}"))?,
        ),
        DriverMode::Dll(path) => InstalledRoots::Dll(DllTrustRootsGuard::install_for(path, &pem)?),
    };
    let config = DriverConfigFixture::new();
    config.set("ProtocolType", "protobuf");
    config.set("TransportEndpoint", &server.endpoint());
    config.set("TransportTlsServerName", "localhost");
    config.set(
        "TransportTokenFile",
        &server.token_path().display().to_string(),
    );
    Ok((config, roots))
}

/// The CLI `--sidecar` path: start each command once as a gRPC server,
/// install its registry key, and run the lifecycle and requested waves against
/// that one server. The process is stopped and reaped when the iteration ends.
pub fn run_cli_sidecars(
    mode: &DriverMode,
    commands: &[String],
    selection: &RunSelection<'_>,
) -> Result<bool, String> {
    let driver = mode
        .driver()
        .map_err(|error| format!("could not create the driver: {error}"))?;

    // Selection and unmatched-name checks precede starting any sidecar.
    let document = if selection.replay {
        let document =
            function_baselines::load(&selection.baselines.function).map_err(|error| {
                format!(
                    "--baseline-dir {}: {error}",
                    selection.baselines.function.display()
                )
            })?;
        Some(select_scenarios(document, selection.scenario_names)?)
    } else {
        None
    };
    let cases = if selection.queries {
        Some(select_query_cases(
            &selection.baselines.query,
            selection.case_names,
        )?)
    } else {
        None
    };
    let parameter_cases = if selection.parameters {
        Some(
            parameter_baselines::parameter_cases_from(&selection.baselines.parameter).map_err(
                |error| {
                    format!(
                        "--baseline-dir {}: {error}",
                        selection.baselines.parameter.display()
                    )
                },
            )?,
        )
    } else {
        None
    };

    // Strict acceptance derives every expected count once from the loaded
    // fixtures; the tier run then asserts them per sidecar.
    let strict_expected = if selection.strict_acceptance {
        let document = document
            .as_ref()
            .ok_or("--strict-acceptance requires the unified run's replay document")?;
        let coverage = function_baseline_replay::replay_coverage(document);
        Some(StrictExpectation {
            replay_replayable: coverage.replayable,
            replay_pending: coverage.pending,
            queries: cases.as_ref().map_or(0, |cases| cases.len()),
            parameters: parameter_cases.as_ref().map_or(0, |cases| cases.len()),
        })
    } else {
        None
    };

    let mut failed_commands = 0;
    for command in commands {
        let env = EnvGuard::new();
        env.set(crate::SAMPLE_DATA_ENV, data_dir());
        let server = GrpcCommandServer::start_with_env(command, selection.sidecar_env)
            .map_err(|error| format!("could not start {command}: {error}"))?;
        // The declared list comes from the sidecar's own hello reply, on the
        // harness's own channel. It is never a checked-in manifest or an
        // environment variable.
        let declarations = if selection.allow_unsupported && selection.replay {
            match probe_declarations(&server) {
                Ok(declared) => Some(declared),
                Err(error) => {
                    println!("FAIL  {command}\n      {error}");
                    failed_commands += 1;
                    continue;
                }
            }
        } else {
            None
        };
        if let Some(declared) = &declarations
            && declared.is_empty()
        {
            println!(
                "sidecar {command} declares no unimplemented functions; \
                     --allow-unsupported is legal only for a starter"
            );
            failed_commands += 1;
            continue;
        }
        let (_config, _roots) = grpc_registry(mode, &server)?;
        // The config fixture owns the ODBC root, so install the user DSN after
        // it exists; it drops before the config restores the environment.
        let _user_dsn = match selection.user_dsn {
            Some(seed) => Some(UserDsnFixture::install(seed)?),
            None => None,
        };

        let mut command_passed = true;
        let mut replay_counts: Option<(usize, usize, usize, usize)> = None;
        let mut query_counts: Option<(usize, usize)> = None;
        let mut parameter_counts: Option<(usize, usize)> = None;
        let mock = is_bundled_mock_sidecar(command);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_ok_path(
                driver.as_ref(),
                &NoLifecycle {
                    connection_string: &selection.connections.lifecycle,
                },
                Expectations {
                    report: false,
                    pidfile: false,
                    mock,
                },
            )
        }));
        let lifecycle_passed = match outcome {
            Ok(()) => {
                println!("PASS  {command}");
                true
            }
            Err(payload) => {
                command_passed = false;
                println!("FAIL  {command}\n      {}", panic_message(payload.as_ref()));
                false
            }
        };
        println!(
            "SUMMARY tier=lifecycle passed={} failed={}",
            u8::from(lifecycle_passed),
            u8::from(!lifecycle_passed)
        );

        if let Some(document) = &document {
            let options = function_baseline_replay::ReplayOptions {
                allow_unsupported: selection.allow_unsupported && selection.replay,
                declared: declarations.as_deref().unwrap_or(&[]),
                connection_string: &selection.connections.replay,
            };
            let summary =
                function_baseline_replay::replay_document_with(driver.as_ref(), document, &options);
            let skips_in_effect = options.allow_unsupported && !options.declared.is_empty();
            println!("replay against: {command}");
            for skipped in &summary.skipped {
                println!(
                    "SKIP  {}\n      {} returned {}; declared unimplemented by the sidecar",
                    skipped.name, skipped.call, skipped.sql_state
                );
            }
            for (name, reason) in &summary.pending {
                println!("PEND  {name}\n      {reason}");
            }
            for (name, error) in &summary.failed {
                println!("FAIL  {name}\n      {error}");
            }
            if skips_in_effect {
                println!(
                    "      {} passed, {} skipped, {} pending, {} failed",
                    summary.passed.len(),
                    summary.skipped.len(),
                    summary.pending.len(),
                    summary.failed.len()
                );
            } else {
                println!(
                    "      {} passed, {} pending, {} failed",
                    summary.passed.len(),
                    summary.pending.len(),
                    summary.failed.len()
                );
            }
            let stale = if skips_in_effect {
                report_coverage(options.declared, &summary)
            } else {
                Vec::new()
            };
            for message in &stale {
                println!("{message}");
            }
            println!(
                "SUMMARY tier=replay passed={} failed={} pending={} skipped={}",
                summary.passed.len(),
                summary.failed.len(),
                summary.pending.len(),
                if skips_in_effect {
                    summary.skipped.len()
                } else {
                    0
                }
            );
            command_passed &= summary.failed.is_empty() && stale.is_empty();
            replay_counts = Some((
                summary.passed.len(),
                summary.failed.len(),
                summary.pending.len(),
                summary.skipped.len(),
            ));
        }
        let mut setup_failed = false;
        if let Some(statements) = selection.setup_sql
            && !crate::setup_sql::run_setup_statements(
                driver.as_ref(),
                &selection.connections.queries,
                statements,
            )
        {
            command_passed = false;
            setup_failed = true;
        }
        if !setup_failed && let Some(cases) = &cases {
            println!("queries against: {command}");
            let outcomes = query_baseline_replay::run_query_cases_with(
                driver.as_ref(),
                cases,
                &selection.connections.queries,
            );
            let mut passed = 0;
            let mut failed = 0;
            for outcome in outcomes {
                match outcome.result {
                    Ok(()) => {
                        println!("PASS  {}", outcome.name);
                        passed += 1;
                    }
                    Err(error) => {
                        println!("FAIL  {}\n      {error}", outcome.name);
                        failed += 1;
                    }
                }
            }
            println!("      {passed} passed, {failed} failed");
            println!("SUMMARY tier=queries passed={passed} failed={failed}");
            command_passed &= failed == 0;
            query_counts = Some((passed, failed));
        }
        if !setup_failed && let Some(cases) = &parameter_cases {
            println!("parameters against: {command}");
            let (passed, failed) =
                print_parameter_outcomes(parameter_baseline_replay::run_parameter_cases_with(
                    driver.as_ref(),
                    cases,
                    &selection.connections.parameters,
                ));
            parameter_counts = Some((passed, failed));
            command_passed &= failed == 0;
        }
        if let Some(expected) = &strict_expected {
            let mut mismatches = Vec::new();
            if !lifecycle_passed {
                mismatches.push("lifecycle expected passed, got failed".to_owned());
            }
            match replay_counts {
                Some((passed, failed, pending, skipped)) => {
                    if failed != 0 {
                        mismatches.push(format!("replay expected 0 failed, got {failed}"));
                    }
                    if skipped != 0 {
                        mismatches.push(format!("replay expected 0 skipped, got {skipped}"));
                    }
                    if passed != expected.replay_replayable {
                        mismatches.push(format!(
                            "replay expected {} passed, got {passed}",
                            expected.replay_replayable
                        ));
                    }
                    if pending != expected.replay_pending {
                        mismatches.push(format!(
                            "replay expected {} pending, got {pending}",
                            expected.replay_pending
                        ));
                    }
                }
                None => mismatches.push("replay expected a run, got none".to_owned()),
            }
            match query_counts {
                Some((passed, failed)) => {
                    if failed != 0 {
                        mismatches.push(format!("queries expected 0 failed, got {failed}"));
                    }
                    if passed != expected.queries {
                        mismatches.push(format!(
                            "queries expected {} passed, got {passed}",
                            expected.queries
                        ));
                    }
                }
                None => mismatches.push("queries expected a run, got none".to_owned()),
            }
            match parameter_counts {
                Some((passed, failed)) => {
                    if failed != 0 {
                        mismatches.push(format!("parameters expected 0 failed, got {failed}"));
                    }
                    if passed != expected.parameters {
                        mismatches.push(format!(
                            "parameters expected {} passed, got {passed}",
                            expected.parameters
                        ));
                    }
                }
                None => mismatches.push("parameters expected a run, got none".to_owned()),
            }
            for mismatch in &mismatches {
                println!("strict acceptance: {mismatch}");
            }
            if !mismatches.is_empty() {
                command_passed = false;
            }
        }
        if !command_passed {
            failed_commands += 1;
        }
    }

    if failed_commands == 0 {
        println!("all {} sidecar(s) passed", commands.len());
        Ok(true)
    } else {
        println!("{failed_commands} of {} sidecar(s) failed", commands.len());
        Ok(false)
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}
