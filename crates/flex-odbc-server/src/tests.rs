//! Server SDK tests: TLS, auth, sessions, cancel, idle, and bounds.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::grpc::sidecar_server::Sidecar;
use flex_odbc_proto::tonic::Code;
use flex_odbc_proto::tonic::Request as TonicRequest;
use flex_odbc_proto::tonic::transport::Channel;
use flex_odbc_proto::{
    AttributeResponse, AuthConfigRequest, AuthConfigResponse, AuthMaterial, BasicAuth,
    BrowseConnectRequest, BrowseConnectResponse, CancelRequest, ConnectRequest,
    DescribeParamRequest, DescribeParamResponse, DisconnectRequest, EnumerateRequest,
    EnumerateResponse, FreeConnectRequest, GetInfoRequest, GetInfoResponse, HelloRequest,
    HelloResponse, MoreResultsRequest, OperationResponse, OperationStatus, PrepareRequest,
    RefreshAuthRequest, RefreshAuthResponse, Request, Response, SetAttributeRequest, SetPosRequest,
    auth_material, request, response,
};
use prost::Message;

use crate::authorization::{AUDIT_FORMAT_CALLS, format_audit_line};
use crate::service::SidecarService;
use crate::session::{BeginCallError, CallOutcome, EnsureSessionError, SessionSlot};
use crate::test_support::{
    TestPki, WAIT, call, call_with_grpc_timeout, client_runtime, connect, try_connect, with_server,
};
use crate::{
    AuthMethod, AuthToken, AuthorizationPolicy, BoundServer, CancelToken, DEFAULT_CALL_TIMEOUT,
    DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION, DEFAULT_CONNECTED_IDLE_TIMEOUT,
    DEFAULT_HTTP2_KEEPALIVE_INTERVAL, DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, DEFAULT_IDLE_TIMEOUT,
    DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS, DEFAULT_TCP_KEEPALIVE, Decision,
    MAX_MESSAGE_SIZE, Operation, RequestContext, ServerConfig, ServerError, SessionFactory,
    SessionHandler, SessionReply, TlsIdentity, bind,
};

const TOKEN: &str = "test-token";

/// The server's request decode bound: 16 MiB, strictly below
/// [`MAX_MESSAGE_SIZE`] (64 MiB). A request body at or below this size is
/// decoded; one larger is rejected before decode.
const DECODE_BOUND: usize = 16 * 1024 * 1024;

/// Bound for calls that carry a megabyte-scale body, so a hung transfer fails
/// instead of wedging the test binary.
const LARGE_CALL_WAIT: Duration = Duration::from_secs(10);

// --- test application -----------------------------------------------------

#[derive(Default)]
struct Metrics {
    creates: AtomicUsize,
    calls: AtomicUsize,
    closes: AtomicUsize,
    /// The token state the handler last observed after its blocking wait.
    token_cancelled: AtomicBool,
    /// Signals the test once the handler has recorded what it observed.
    token_observed: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

impl Metrics {
    /// Signal `sender` once the handler has recorded its token observation.
    fn watch_token(&self, sender: std::sync::mpsc::Sender<()>) {
        *lock(&self.token_observed) = Some(sender);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Echo,
    PanicOnce,
    BlockOperations,
    BlockHello,
    BlockGetInfo,
    ObserveToken,
    CloseOnFreeEnv,
}

struct Gate {
    started: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
    open: std::sync::Mutex<bool>,
    condvar: std::sync::Condvar,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            started: std::sync::Mutex::new(None),
            open: std::sync::Mutex::new(false),
            condvar: std::sync::Condvar::new(),
        })
    }

    fn watch(&self, sender: std::sync::mpsc::Sender<()>) {
        *lock(&self.started) = Some(sender);
    }

    fn wait(&self) {
        if let Some(sender) = lock(&self.started).take() {
            sender.send(()).unwrap_or(());
        }
        let mut open = lock(&self.open);
        while !*open {
            open = self.condvar.wait(open).expect("gate wait");
        }
    }

    fn release(&self) {
        *lock(&self.open) = true;
        self.condvar.notify_all();
    }
}

struct Factory {
    metrics: Arc<Metrics>,
    mode: Mode,
    gate: Arc<Gate>,
}

impl Factory {
    fn new(metrics: &Arc<Metrics>, mode: Mode) -> Self {
        Self {
            metrics: Arc::clone(metrics),
            mode,
            gate: Gate::new(),
        }
    }

    fn with_gate(metrics: &Arc<Metrics>, mode: Mode, gate: &Arc<Gate>) -> Self {
        Self {
            metrics: Arc::clone(metrics),
            mode,
            gate: Arc::clone(gate),
        }
    }
}

impl SessionFactory for Factory {
    type Session = TestSession;

    fn create(&self) -> Result<TestSession, String> {
        let id = self.metrics.creates.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(TestSession {
            id,
            metrics: Arc::clone(&self.metrics),
            mode: self.mode,
            gate: Arc::clone(&self.gate),
            panicked: false,
            pending_token: None,
            connected: 0,
        })
    }
}

struct TestSession {
    id: usize,
    metrics: Arc<Metrics>,
    mode: Mode,
    gate: Arc<Gate>,
    panicked: bool,
    pending_token: Option<CancelToken>,
    /// Connections between a successful connect and its disconnect/free.
    connected: usize,
}

impl SessionHandler for TestSession {
    fn call(&mut self, request: Request, token: CancelToken) -> SessionReply {
        self.pending_token = Some(token);
        self.metrics.calls.fetch_add(1, Ordering::SeqCst);
        let request_id = request.request_id;

        if matches!(request.body, Some(request::Body::Hello(_))) {
            if self.mode == Mode::BlockHello {
                self.gate.wait();
            }
            return SessionReply {
                response: reply(
                    request_id,
                    response::Body::Hello(HelloResponse {
                        version: 1,
                        implementation: format!("test-session-{}", self.id),
                        supports_cancel: false,
                        supports_auth_material: false,
                        supports_auth_config: false,
                        supports_integrated_auth: false,
                        supports_certificate_auth: false,
                        supports_static_cursor: false,
                        supports_bookmarks: false,
                        supports_auth_refresh: false,
                        supports_output_parameters: false,
                        supports_set_pos: false,
                        supports_enumeration: false,
                        supports_wide_decimal: false,
                        supports_raw_sql: false,
                        supports_type_info: false,
                        supports_txn_capable: false,
                        supports_get_info_advertisement: false,
                        supports_parameter_arrays: false,
                        supports_transactions: false,
                        supports_user_name: false,
                        supports_bulk_operations: false,
                        supports_browse_connect: false,
                        get_info_values: Vec::new(),
                        unimplemented_functions: Vec::new(),
                    }),
                ),
                close: false,
            };
        }

        if matches!(request.body, Some(request::Body::Connect(_))) {
            self.connected += 1;
        }
        if matches!(
            request.body,
            Some(request::Body::Disconnect(_) | request::Body::FreeConnect(_))
        ) {
            self.connected = self.connected.saturating_sub(1);
        }

        if matches!(request.body, Some(request::Body::FreeEnv(_)))
            && self.mode == Mode::CloseOnFreeEnv
        {
            return SessionReply {
                response: operation_success(request_id),
                close: true,
            };
        }

        if self.mode == Mode::PanicOnce && !self.panicked {
            self.panicked = true;
            panic!("test handler panic");
        }

        if self.mode == Mode::BlockOperations
            || (self.mode == Mode::BlockGetInfo
                && matches!(request.body, Some(request::Body::GetInfo(_))))
        {
            self.gate.wait();
        }

        if self.mode == Mode::ObserveToken {
            // Wait until the test has sent its cancel, then record what the
            // handler sees.
            self.gate.wait();
            let cancelled = self
                .pending_token
                .as_ref()
                .is_some_and(CancelToken::is_cancelled);
            self.metrics
                .token_cancelled
                .store(cancelled, Ordering::SeqCst);
            if let Some(sender) = lock(&self.metrics.token_observed).take() {
                sender.send(()).unwrap_or(());
            }
        }

        SessionReply {
            response: operation_success(request_id),
            close: false,
        }
    }

    fn connected_count(&self) -> usize {
        self.connected
    }

    fn close(&mut self) {
        self.metrics.closes.fetch_add(1, Ordering::SeqCst);
    }
}

// --- helpers --------------------------------------------------------------

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn reply(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: 1,
        request_id,
        body: Some(body),
    }
}

fn operation_success(request_id: u64) -> Response {
    reply(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id: 0,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

fn request(request_id: u64, body: request::Body) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(body),
    }
}

fn hello(request_id: u64) -> Request {
    request(
        request_id,
        request::Body::Hello(HelloRequest {
            min_version: 1,
            max_version: 1,
            supports_cancel: true,
            supports_auth_material: false,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
            supports_static_cursor: false,
            supports_bookmarks: false,
            supports_auth_refresh: false,
            supports_output_parameters: false,
            supports_set_pos: false,
            supports_enumeration: false,
            supports_type_info: false,
            supports_get_info_advertisement: true,
            supports_parameter_arrays: true,
            supports_transactions: true,
            supports_bulk_operations: false,
            supports_browse_connect: false,
        }),
    )
}

fn alloc_env(request_id: u64) -> Request {
    request(request_id, request::Body::AllocEnv(Default::default()))
}

fn free_env(request_id: u64) -> Request {
    request(request_id, request::Body::FreeEnv(Default::default()))
}

fn alloc_connect(request_id: u64) -> Request {
    request(request_id, request::Body::AllocConnect(Default::default()))
}

fn disconnect(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::Disconnect(DisconnectRequest { connection_id }),
    )
}

fn free_connect(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::FreeConnect(FreeConnectRequest { connection_id }),
    )
}

fn cancel(request_id: u64, target: u64) -> Request {
    request(
        request_id,
        request::Body::Cancel(CancelRequest {
            target_request_id: target,
        }),
    )
}

fn operation(response: &Response) -> &OperationResponse {
    match &response.body {
        Some(response::Body::Operation(operation)) => operation,
        _ => panic!("expected an operation reply, got another body"),
    }
}

fn hello_response(response: &Response) -> &HelloResponse {
    match &response.body {
        Some(response::Body::Hello(hello)) => hello,
        _ => panic!("expected a hello reply, got another body"),
    }
}

fn cancel_response(response: &Response) -> &flex_odbc_proto::CancelResponse {
    match &response.body {
        Some(response::Body::Cancel(cancel)) => cancel,
        _ => panic!("expected a cancel reply, got another body"),
    }
}

fn config(pki: &TestPki, token: Option<&str>, idle_timeout: Duration) -> ServerConfig {
    ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: pki.server.clone(),
        token: token.map(AuthToken::new),
        idle_timeout,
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

async fn wait_live(bound: &BoundServer, expected: usize) {
    let deadline = Instant::now() + WAIT;
    while bound.live_connections() != expected && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        bound.live_connections(),
        expected,
        "expected {expected} live connection(s)"
    );
}

/// Like [`call`], bounded by [`WAIT`] so a hung server fails the test instead
/// of wedging the binary.
async fn call_bounded(
    client: &mut SidecarClient<Channel>,
    request: Request,
    token: Option<&str>,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    tokio::time::timeout(WAIT, call(client, request, token))
        .await
        .expect("the call did not answer within WAIT")
}

/// Like [`call_bounded`], with a bound sized for megabyte-scale bodies.
async fn call_bounded_large(
    client: &mut SidecarClient<Channel>,
    request: Request,
    token: Option<&str>,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    tokio::time::timeout(LARGE_CALL_WAIT, call(client, request, token))
        .await
        .expect("the call did not answer within LARGE_CALL_WAIT")
}

/// A `connect` request whose connection string is `length` copies of `x`.
fn connect_request_with_string_len(request_id: u64, length: usize) -> Request {
    request(
        request_id,
        request::Body::Connect(flex_odbc_proto::ConnectRequest {
            connection_string: "x".repeat(length),
            connection_id: 0,
            auth: None,
        }),
    )
}

/// Two requests around `target`: one whose encoded length is exactly `target`
/// and the next, which is strictly above it.
fn requests_around_encoded_size(request_id: u64, target: usize) -> (Request, Request) {
    let base = connect_request_with_string_len(request_id, 0).encoded_len();
    let mut length = target.saturating_sub(base);
    for _ in 0..16 {
        let encoded = connect_request_with_string_len(request_id, length).encoded_len();
        if encoded == target {
            break;
        }
        if encoded > target {
            length -= encoded - target;
        } else {
            length += target - encoded;
        }
    }
    let at_or_below = connect_request_with_string_len(request_id, length);
    let above = connect_request_with_string_len(request_id, length + 1);
    assert_eq!(at_or_below.encoded_len(), target);
    assert!(above.encoded_len() > target);
    (at_or_below, above)
}

/// Retry a TLS connection until the pre-auth slot is freed, bounded by `WAIT`.
async fn connect_within_wait(addr: std::net::SocketAddr, pki: &TestPki) -> SidecarClient<Channel> {
    let deadline = Instant::now() + WAIT;
    loop {
        match try_connect(addr, pki, false).await {
            Ok(client) => return client,
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) => panic!("the connection was refused after the slot was freed: {error}"),
        }
    }
}

// --- tests ----------------------------------------------------------------

#[test]
fn session_is_created_per_channel_and_serves_handshake() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;
            let mut second = connect(addr, &pki, false).await;

            let first_hello = call(&mut first, hello(1), Some(TOKEN))
                .await
                .expect("first hello");
            let second_hello = call(&mut second, hello(2), Some(TOKEN))
                .await
                .expect("second hello");

            assert_eq!(first_hello.request_id, 1);
            assert_eq!(first_hello.protocol_version, 1);
            assert!(hello_response(&first_hello).supports_cancel);
            assert_eq!(second_hello.request_id, 2);
            assert!(hello_response(&second_hello).supports_cancel);
            assert_ne!(
                hello_response(&first_hello).implementation,
                hello_response(&second_hello).implementation,
                "each channel must have its own session"
            );

            let first_env = call(&mut first, alloc_env(3), Some(TOKEN))
                .await
                .expect("first alloc_env");
            assert_eq!(first_env.request_id, 3);
            assert!(operation(&first_env).success);
            let second_env = call(&mut second, alloc_env(4), Some(TOKEN))
                .await
                .expect("second alloc_env");
            assert_eq!(second_env.request_id, 4);
            assert!(operation(&second_env).success);

            wait_live(&bound, 2).await;
            drop(first);
            drop(second);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(metrics.creates.load(Ordering::SeqCst), 2);
}

#[test]
fn advertise_cancel_controls_the_hello_reply_bit() {
    let pki = TestPki::generate();

    let metrics = Arc::new(Metrics::default());
    let mut withheld = config(&pki, Some(TOKEN), Duration::ZERO);
    withheld.advertise_cancel = false;
    let bound = bind(withheld, Factory::new(&metrics, Mode::Echo)).expect("bind");
    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let reply = call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello reply");
            assert!(
                !hello_response(&reply).supports_cancel,
                "advertise_cancel = false withholds the capability"
            );
        });
    });

    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");
    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let reply = call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello reply");
            assert!(
                hello_response(&reply).supports_cancel,
                "advertise_cancel = true advertises the capability"
            );
        });
    });
}

#[test]
fn free_env_reply_closes_the_session_once() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::CloseOnFreeEnv),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let closed = call(&mut client, free_env(1), Some(TOKEN))
                .await
                .expect("free_env reply is returned");
            assert!(operation(&closed).success);

            let error = call(&mut client, alloc_env(2), Some(TOKEN))
                .await
                .expect_err("a later call on the closed session fails");
            assert_eq!(error.code(), Code::FailedPrecondition);

            let error = call(&mut client, cancel(3, 2), Some(TOKEN))
                .await
                .expect_err("a cancel after close is rejected");
            assert_eq!(error.code(), Code::FailedPrecondition);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn cancel_wins_and_the_original_call_reports_hy008() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let handshake = call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            assert!(hello_response(&handshake).supports_cancel);

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let original =
                tokio::spawn(async move { call(&mut worker, alloc_env(2), Some(TOKEN)).await });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let cancelled = call(&mut client, cancel(3, 2), Some(TOKEN))
                .await
                .expect("cancel reply");
            let cancel = cancel_response(&cancelled);
            assert!(cancel.accepted);
            assert!(cancel.success);

            let original = original
                .await
                .expect("the original call task")
                .expect("the original call answers HY008");
            let original_operation = operation(&original);
            assert!(!original_operation.success);
            assert_eq!(original_operation.sql_state, "HY008");

            // The data slot stays busy until the cancelled handler really
            // returns, so a second data request is rejected rather than
            // queueing on the handler mutex. Release the gate before asserting
            // so a red run cannot leave the handler blocked at shutdown.
            let while_gated = tokio::time::timeout(
                WAIT,
                call(&mut client, prepare_request(5, 1, 1), Some(TOKEN)),
            )
            .await;
            gate.release();
            let while_gated = while_gated
                .expect("a second data request must answer while the handler runs")
                .expect("the second data request answers");
            assert_eq!(operation(&while_gated).sql_state, "HY010");

            // Releasing the gate only lets the blocked handler resume; its
            // data-slot guard drops a moment later. Poll a bounded data request
            // until the slot is free instead of racing the guard drop, which
            // can answer HY010 under load.
            let later = tokio::time::timeout(WAIT, async {
                let mut request_id = 4;
                loop {
                    let reply = call(&mut client, alloc_env(request_id), Some(TOKEN))
                        .await
                        .expect("alloc_env answers");
                    if operation(&reply).success {
                        break reply;
                    }
                    request_id += 1;
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn cancel_for_a_completed_request_reports_success() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, alloc_env(1), Some(TOKEN))
                .await
                .expect("alloc_env");

            // The reference: a cancel with no operation in progress "has no
            // effect", so a target that already finished is a successful,
            // accepted cancel (ADR 0002 decision 4).
            let cancelled = call(&mut client, cancel(2, 1), Some(TOKEN))
                .await
                .expect("cancel reply");
            let cancel = cancel_response(&cancelled);
            assert!(cancel.accepted);
            assert!(
                cancel.success,
                "a cancel for a finished operation must report success"
            );
            assert!(
                cancel.sql_state.is_empty(),
                "a successful cancel posts no SQLSTATE"
            );

            let later = call(&mut client, alloc_env(3), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn cancel_trips_the_handler_token_and_a_later_call_is_untripped() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let (observed_tx, observed_rx) = std::sync::mpsc::channel();
    metrics.watch_token(observed_tx);
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::ObserveToken, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let original =
                tokio::spawn(async move { call(&mut worker, alloc_env(2), Some(TOKEN)).await });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let cancelled = call(&mut client, cancel(3, 2), Some(TOKEN))
                .await
                .expect("cancel reply");
            assert!(cancel_response(&cancelled).success);

            gate.release();
            let original = original
                .await
                .expect("the original call task")
                .expect("the original call answers HY008");
            assert_eq!(operation(&original).sql_state, "HY008");
            // The transport answers HY008 as soon as the cancel signal fires,
            // which can precede the handler's own observation. Wait for the
            // handler to record it before reading the metric.
            observed_rx
                .recv_timeout(WAIT)
                .expect("the handler recorded its token observation");
            assert!(
                metrics.token_cancelled.load(Ordering::SeqCst),
                "the handler observes the tripped token"
            );

            // The next call registers a fresh, untripped token.
            metrics.token_cancelled.store(false, Ordering::SeqCst);
            let later = call(&mut client, alloc_env(4), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);
            assert!(
                !metrics.token_cancelled.load(Ordering::SeqCst),
                "a new call has an untripped token"
            );

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn duplicate_in_flight_request_id_is_rejected() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let original =
                tokio::spawn(async move { call(&mut worker, alloc_env(2), Some(TOKEN)).await });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let duplicate = call(&mut client, alloc_env(2), Some(TOKEN))
                .await
                .expect_err("a duplicate in-flight id is rejected");
            assert_eq!(duplicate.code(), Code::FailedPrecondition);
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                2,
                "the duplicate must not reach the handler"
            );

            gate.release();
            let original = original
                .await
                .expect("the original call task")
                .expect("the first call still answers");
            assert!(operation(&original).success);

            let later = call(&mut client, alloc_env(3), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn second_data_request_while_one_is_in_flight_is_hy010() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            // One genuine data operation (a prepare) is in flight, blocked in
            // the handler on the gate.
            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the first handler call did not start");

            // A second data request with its own request id must answer `HY010`
            // promptly, not queue behind the first. Time-bound it so the
            // pre-fix code (which waits on the handler mutex) reports a failure
            // instead of hanging.
            let second = tokio::time::timeout(
                WAIT,
                call(&mut client, prepare_request(3, 1, 1), Some(TOKEN)),
            )
            .await;
            let calls_while_gated = metrics.calls.load(Ordering::SeqCst);

            // Release the gate and join the first call before recording any
            // contract failure, so a red run still returns instead of leaving
            // the handler blocked.
            gate.release();
            let first = first
                .await
                .expect("the first call task")
                .expect("the first call still answers");
            assert!(
                operation(&first).success,
                "the first call completes normally after the gate releases"
            );

            let second = second.expect("the second data request must not block behind the first");
            let second = second.expect("the second data request answers");
            let second = operation(&second);
            assert!(
                !second.success,
                "a second in-flight data request is rejected"
            );
            assert_eq!(second.sql_state, "HY010");
            assert_eq!(
                calls_while_gated, 2,
                "the rejected request must not reach the handler"
            );

            let third = tokio::time::timeout(
                WAIT,
                call(&mut client, prepare_request(4, 1, 1), Some(TOKEN)),
            )
            .await
            .expect("the session stays usable after a rejected second request")
            .expect("the third data request answers");
            assert!(operation(&third).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn client_cancellation_keeps_the_data_slot_until_the_handler_returns() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            // A client deadline drops the call while the handler keeps running.
            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut dropped = client.clone();
            let task = tokio::spawn(async move {
                tokio::time::timeout(
                    Duration::from_millis(50),
                    call(&mut dropped, prepare_request(2, 1, 1), Some(TOKEN)),
                )
                .await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");
            let dropped = task.await.expect("the dropped call task");
            assert!(dropped.is_err(), "the client deadline should drop the call");

            // The data slot stays busy until the handler really returns, so a
            // second data request is rejected instead of queueing on the
            // handler mutex.
            let second = tokio::time::timeout(
                WAIT,
                call(&mut client, prepare_request(3, 1, 1), Some(TOKEN)),
            )
            .await;
            gate.release();
            let second = second
                .expect("a second data request must answer instead of queueing behind the handler")
                .expect("the second data request answers");
            let second = operation(&second);
            assert!(!second.success);
            assert_eq!(second.sql_state, "HY010");

            let later = call(&mut client, prepare_request(4, 1, 1), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn channel_close_runs_session_cleanup() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            wait_live(&bound, 1).await;

            drop(client);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn reap_finished_tasks_removes_only_completed_entries() {
    client_runtime().block_on(async {
        let mut tasks = tokio::task::JoinSet::new();
        let finished = tasks.spawn(async {});
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
        let pending = tasks.spawn(async move {
            release_rx.await.unwrap_or(());
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(finished.is_finished(), "the finished task did not complete");
        assert!(!pending.is_finished());

        crate::server::reap_finished_tasks(&mut tasks);
        assert_eq!(tasks.len(), 1, "only the pending task must remain");
        assert!(!pending.is_finished());

        let started = Instant::now();
        crate::server::reap_finished_tasks(&mut tasks);
        assert!(started.elapsed() < WAIT, "the reap must not wait");
        assert_eq!(tasks.len(), 1, "the pending task must stay in the set");

        release_tx.send(()).unwrap_or(());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(pending.is_finished(), "the pending task did not complete");

        crate::server::reap_finished_tasks(&mut tasks);
        assert!(tasks.is_empty(), "the completed task must be reaped");
    });
}

#[test]
fn accept_serves_connection_after_close_and_shuts_down_cleanly() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;
            let reply = call_bounded(&mut first, hello(1), Some(TOKEN))
                .await
                .expect("first hello");
            assert!(hello_response(&reply).supports_cancel);
            wait_live(&bound, 1).await;
            drop(first);
            wait_live(&bound, 0).await;

            let mut second = connect(addr, &pki, false).await;
            let reply = call_bounded(&mut second, hello(2), Some(TOKEN))
                .await
                .expect("second hello");
            assert!(hello_response(&reply).supports_cancel);
            wait_live(&bound, 1).await;
            drop(second);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(metrics.creates.load(Ordering::SeqCst), 2);
    assert_eq!(metrics.closes.load(Ordering::SeqCst), 2);
}

#[test]
fn idle_channel_is_closed_and_cleaned_up() {
    let idle = Duration::from_millis(100);

    // A quiet channel is idle-closed.
    {
        let pki = TestPki::generate();
        let metrics = Arc::new(Metrics::default());
        let bound = bind(
            config(&pki, Some(TOKEN), idle),
            Factory::new(&metrics, Mode::Echo),
        )
        .expect("bind");

        with_server(&bound, |addr| {
            client_runtime().block_on(async {
                let mut client = connect(addr, &pki, false).await;
                call(&mut client, hello(1), Some(TOKEN))
                    .await
                    .expect("hello");
                wait_live(&bound, 1).await;
                wait_live(&bound, 0).await;
            });
        });
        assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
    }

    // An in-flight call is not idle-closed.
    {
        let pki = TestPki::generate();
        let metrics = Arc::new(Metrics::default());
        let gate = Gate::new();
        let bound = bind(
            config(&pki, Some(TOKEN), idle),
            Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
        )
        .expect("bind");

        with_server(&bound, |addr| {
            client_runtime().block_on(async {
                let mut client = connect(addr, &pki, false).await;
                call(&mut client, hello(1), Some(TOKEN))
                    .await
                    .expect("hello");

                let (started_tx, started_rx) = std::sync::mpsc::channel();
                gate.watch(started_tx);
                let mut worker = client.clone();
                let task =
                    tokio::spawn(async move { call(&mut worker, alloc_env(2), Some(TOKEN)).await });
                started_rx
                    .recv_timeout(WAIT)
                    .expect("the handler did not start");

                tokio::time::sleep(idle * 3).await;
                assert_eq!(
                    bound.live_connections(),
                    1,
                    "an in-flight call must not be idle-closed"
                );

                gate.release();
                task.await
                    .expect("the in-flight task")
                    .expect("the in-flight call");
                wait_live(&bound, 0).await;
            });
        });
        assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
    }

    // An allocated but never-connected connection does not hold the channel.
    {
        let pki = TestPki::generate();
        let metrics = Arc::new(Metrics::default());
        let bound = bind(
            config(&pki, Some(TOKEN), idle),
            Factory::new(&metrics, Mode::Echo),
        )
        .expect("bind");

        with_server(&bound, |addr| {
            client_runtime().block_on(async {
                let mut client = connect(addr, &pki, false).await;
                call(&mut client, hello(1), Some(TOKEN))
                    .await
                    .expect("hello");
                call(&mut client, alloc_connect(2), Some(TOKEN))
                    .await
                    .expect("alloc_connect");
                wait_live(&bound, 1).await;
                wait_live(&bound, 0).await;
            });
        });
        assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn connected_session_is_not_idle_closed() {
    let idle = Duration::from_millis(100);

    // A connected session holds the channel open; disconnect lets it close.
    {
        let pki = TestPki::generate();
        let metrics = Arc::new(Metrics::default());
        let bound = bind(
            config(&pki, Some(TOKEN), idle),
            Factory::new(&metrics, Mode::Echo),
        )
        .expect("bind");

        with_server(&bound, |addr| {
            client_runtime().block_on(async {
                let mut client = connect(addr, &pki, false).await;
                call(&mut client, hello(1), Some(TOKEN))
                    .await
                    .expect("hello");
                call(&mut client, alloc_connect(2), Some(TOKEN))
                    .await
                    .expect("alloc_connect");
                call(&mut client, connect_request(3, 1, "csv"), Some(TOKEN))
                    .await
                    .expect("connect");
                wait_live(&bound, 1).await;

                tokio::time::sleep(idle * 4).await;
                assert_eq!(
                    bound.live_connections(),
                    1,
                    "a connected session must not be idle-closed"
                );
                assert_eq!(
                    metrics.closes.load(Ordering::SeqCst),
                    0,
                    "cleanup must not run while a connection is connected"
                );

                call(&mut client, disconnect(4, 1), Some(TOKEN))
                    .await
                    .expect("disconnect");
                wait_live(&bound, 0).await;
            });
        });
        assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
    }

    // free_connect releases the last connected connection too.
    {
        let pki = TestPki::generate();
        let metrics = Arc::new(Metrics::default());
        let bound = bind(
            config(&pki, Some(TOKEN), idle),
            Factory::new(&metrics, Mode::Echo),
        )
        .expect("bind");

        with_server(&bound, |addr| {
            client_runtime().block_on(async {
                let mut client = connect(addr, &pki, false).await;
                call(&mut client, hello(1), Some(TOKEN))
                    .await
                    .expect("hello");
                call(&mut client, alloc_connect(2), Some(TOKEN))
                    .await
                    .expect("alloc_connect");
                call(&mut client, connect_request(3, 1, "csv"), Some(TOKEN))
                    .await
                    .expect("connect");
                wait_live(&bound, 1).await;

                tokio::time::sleep(idle * 4).await;
                assert_eq!(
                    bound.live_connections(),
                    1,
                    "a connected session must not be idle-closed"
                );
                assert_eq!(metrics.closes.load(Ordering::SeqCst), 0);

                call(&mut client, free_connect(4, 1), Some(TOKEN))
                    .await
                    .expect("free_connect");
                wait_live(&bound, 0).await;
            });
        });
        assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn missing_or_wrong_token_is_unauthenticated() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;

            let missing = call(&mut client, hello(1), None)
                .await
                .expect_err("no token is unauthenticated");
            assert_eq!(missing.code(), Code::Unauthenticated);
            let wrong = call(&mut client, hello(2), Some("wrong-token"))
                .await
                .expect_err("a wrong token is unauthenticated");
            assert_eq!(wrong.code(), Code::Unauthenticated);
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                0,
                "the handler must not run before authentication"
            );

            call(&mut client, hello(3), Some(TOKEN))
                .await
                .expect("the correct token dispatches");
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn mutual_tls_is_required_when_a_client_ca_is_configured() {
    let pki = TestPki::generate().with_mutual_tls();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, None, Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            // Without a client certificate the TLS handshake or the first call
            // is rejected; either way nothing is dispatched.
            match try_connect(addr, &pki, false).await {
                Err(_) => {}
                Ok(mut client) => {
                    let result = tokio::time::timeout(
                        WAIT,
                        client.call(flex_odbc_proto::tonic::Request::new(hello(1))),
                    )
                    .await;
                    if let Ok(Ok(_)) = result {
                        panic!("a client without a certificate must not dispatch");
                    }
                }
            }
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 0);

            let mut client = connect(addr, &pki, true).await;
            let handshake = call(&mut client, hello(2), None)
                .await
                .expect("the minted client certificate dispatches");
            assert_eq!(handshake.request_id, 2);
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn plaintext_client_cannot_reach_the_listener() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let endpoint = flex_odbc_proto::tonic::transport::Endpoint::from_shared(format!(
                "http://127.0.0.1:{}",
                addr.port()
            ))
            .expect("plaintext endpoint")
            .connect_timeout(WAIT);
            match endpoint.connect().await {
                Err(_) => {}
                Ok(channel) => {
                    let mut client = SidecarClient::new(channel);
                    let result =
                        tokio::time::timeout(WAIT, call(&mut client, hello(1), Some(TOKEN))).await;
                    if let Ok(Ok(_)) = result {
                        panic!("a plaintext client must not dispatch");
                    }
                }
            }
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 0);
        });
    });
}

#[test]
fn no_credential_configuration_is_rejected() {
    let pki = TestPki::generate();
    let anonymous = ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: pki.server.clone(),
        token: None,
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
    assert!(matches!(anonymous.validate(), Err(ServerError::Config(_))));
    assert!(
        bind(
            anonymous,
            Factory::new(&Arc::new(Metrics::default()), Mode::Echo)
        )
        .is_err(),
        "bind must reject an anonymous listener"
    );

    let bad = TlsIdentity {
        cert_pem: b"not a certificate".to_vec(),
        key_pem: pki.server.key_pem.clone(),
        client_ca_pem: None,
    };
    let config = ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: bad,
        token: Some(AuthToken::new("super-secret-token")),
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
    let error = config
        .validate()
        .expect_err("unparseable PEM is a config error");
    assert!(!format!("{error}").contains("super-secret-token"));

    assert!(AuthToken::from_first_line(b"").is_err());
    assert!(AuthToken::from_first_line(b"   \r\n").is_err());
    let token = AuthToken::from_first_line(b"  a-token \r\nsecond line").expect("first line");
    assert_eq!(token.expose(), "a-token");
}

#[test]
fn oversize_request_is_rejected_before_dispatch() {
    assert_eq!(MAX_MESSAGE_SIZE, 67_108_864);

    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let oversize = request(
                1,
                request::Body::Connect(flex_odbc_proto::ConnectRequest {
                    connection_string: "x".repeat(MAX_MESSAGE_SIZE + 1),
                    connection_id: 0,
                    auth: None,
                }),
            );
            assert!(oversize.encoded_len() > MAX_MESSAGE_SIZE);

            let error = call(&mut client, oversize, Some(TOKEN))
                .await
                .expect_err("an oversize message is rejected");
            assert!(
                matches!(error.code(), Code::ResourceExhausted | Code::OutOfRange),
                "unexpected status: {error:?}"
            );
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 0);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn authorization_runs_before_the_request_body_is_decoded() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;

            // A body just above the server's decode bound with a missing or
            // wrong token is still an authentication failure: the auth check
            // must not depend on the body being decodable.
            let above_bound = || connect_request_with_string_len(1, DECODE_BOUND + 1);
            assert!(above_bound().encoded_len() > DECODE_BOUND);
            let missing_above = call_bounded_large(&mut client, above_bound(), None)
                .await
                .expect_err("a missing token is unauthenticated");
            assert_eq!(
                missing_above.code(),
                Code::Unauthenticated,
                "an oversize unauthenticated body must not surface a decode error: {missing_above:?}"
            );
            let wrong_above =
                call_bounded_large(&mut client, above_bound(), Some("wrong-token"))
                    .await
                    .expect_err("a wrong token is unauthenticated");
            assert_eq!(
                wrong_above.code(),
                Code::Unauthenticated,
                "an oversize authenticated-wrong body must not surface a decode error: {wrong_above:?}"
            );

            // A body above the 64 MiB wire bound proves ordering on a tree
            // whose decode bound is still 64 MiB: decode runs first there, so
            // only pre-decode auth answers Unauthenticated.
            let oversize = || connect_request_with_string_len(2, MAX_MESSAGE_SIZE + 1);
            assert!(oversize().encoded_len() > MAX_MESSAGE_SIZE);
            let missing = call_bounded_large(&mut client, oversize(), None)
                .await
                .expect_err("a missing token is unauthenticated");
            assert_eq!(
                missing.code(),
                Code::Unauthenticated,
                "authorization must reject before the body is decoded: {missing:?}"
            );
            let wrong = call_bounded_large(&mut client, oversize(), Some("wrong-token"))
                .await
                .expect_err("a wrong token is unauthenticated");
            assert_eq!(
                wrong.code(),
                Code::Unauthenticated,
                "authorization must reject before the body is decoded: {wrong:?}"
            );
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                0,
                "the handler must not run for an unauthenticated oversize request"
            );
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                0,
                "an unauthenticated oversize request creates no session"
            );

            let valid = call_bounded_large(&mut client, oversize(), Some(TOKEN))
                .await
                .expect_err("a valid token still rejects an oversize body at decode");
            assert!(
                matches!(valid.code(), Code::ResourceExhausted | Code::OutOfRange),
                "unexpected status for a valid-token oversize request: {valid:?}"
            );
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                0,
                "the handler must not run for an oversize request"
            );

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn decode_bound_rejects_messages_above_the_limit_and_accepts_the_limit() {
    const { assert!(DECODE_BOUND < MAX_MESSAGE_SIZE) };

    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let (at_limit, over_limit) = requests_around_encoded_size(1, DECODE_BOUND);
            assert_eq!(
                at_limit.encoded_len(),
                DECODE_BOUND,
                "the accepted body must sit exactly at the decode bound"
            );
            assert_eq!(over_limit.encoded_len(), DECODE_BOUND + 1);
            assert!(
                over_limit.encoded_len() <= MAX_MESSAGE_SIZE,
                "the rejected body must be below the 64 MiB wire bound so only the lowered bound can reject it"
            );

            let rejected = call_bounded_large(&mut client, over_limit, Some(TOKEN))
                .await
                .expect_err("a body above the decode bound is rejected at decode");
            assert!(
                matches!(rejected.code(), Code::ResourceExhausted | Code::OutOfRange),
                "unexpected status for a body above the decode bound: {rejected:?}"
            );
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                0,
                "the handler must not run for a body above the decode bound"
            );

            let accepted = call_bounded_large(&mut client, at_limit, Some(TOKEN))
                .await
                .expect("a body at the decode bound is decoded and dispatched");
            assert!(operation(&accepted).success);
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                1,
                "the handler runs for a body at the decode bound"
            );

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn mutual_tls_calls_reach_the_decode_bound_without_a_bearer_token() {
    let pki = TestPki::generate().with_mutual_tls();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, None, Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, true).await;

            let oversize = connect_request_with_string_len(1, MAX_MESSAGE_SIZE + 1);
            assert!(oversize.encoded_len() > MAX_MESSAGE_SIZE);
            let rejected = call_bounded_large(&mut client, oversize, None)
                .await
                .expect_err("a client-CA-authenticated oversize body reaches decode");
            assert!(
                matches!(rejected.code(), Code::ResourceExhausted | Code::OutOfRange),
                "unexpected status for an oversize client-CA request: {rejected:?}"
            );
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 0);
            assert_eq!(metrics.creates.load(Ordering::SeqCst), 0);

            let hello_reply = call_bounded(&mut client, hello(2), None)
                .await
                .expect("a client-CA-authenticated call dispatches");
            assert!(matches!(hello_reply.body, Some(response::Body::Hello(_))));
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn handler_panic_returns_internal_and_keeps_the_session() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::PanicOnce),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let error = call(&mut client, alloc_env(1), Some(TOKEN))
                .await
                .expect_err("a panicking handler answers Internal");
            assert_eq!(error.code(), Code::Internal);

            let later = call(&mut client, alloc_env(2), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn auth_token_debug_and_errors_redact_the_secret() {
    let token = AuthToken::new("s3cret-token");
    assert_eq!(format!("{token:?}"), "AuthToken(***)");
    assert_eq!(format!("{token}"), "AuthToken(***)");

    let pki = TestPki::generate();
    let config = ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: TlsIdentity {
            cert_pem: b"broken".to_vec(),
            key_pem: pki.server.key_pem.clone(),
            client_ca_pem: None,
        },
        token: Some(AuthToken::new("s3cret-token")),
        idle_timeout: DEFAULT_IDLE_TIMEOUT,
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
    assert!(!format!("{config:?}").contains("s3cret-token"));
    let error = config.validate().expect_err("broken PEM");
    assert!(!format!("{error}").contains("s3cret-token"));
}

// --- authorization policy -------------------------------------------------

#[derive(Debug, Clone)]
struct RecordedContext {
    method: AuthMethod,
    principal: String,
    operation: Operation,
    connection_id: Option<u64>,
    statement_id: Option<u64>,
    connection_string: Option<String>,
}

struct TestPolicy {
    contexts: std::sync::Mutex<Vec<RecordedContext>>,
    consulted: AtomicUsize,
    deny_all: bool,
    deny: Vec<&'static str>,
    panic_on: Vec<&'static str>,
}

impl TestPolicy {
    fn new(deny_all: bool, deny: &[&'static str], panic_on: &[&'static str]) -> Arc<Self> {
        Arc::new(Self {
            contexts: std::sync::Mutex::new(Vec::new()),
            consulted: AtomicUsize::new(0),
            deny_all,
            deny: deny.to_vec(),
            panic_on: panic_on.to_vec(),
        })
    }

    fn allow_all() -> Arc<Self> {
        Self::new(false, &[], &[])
    }

    fn deny_all() -> Arc<Self> {
        Self::new(true, &[], &[])
    }

    fn denying(operations: &[&'static str]) -> Arc<Self> {
        Self::new(false, operations, &[])
    }

    fn panicking() -> Arc<Self> {
        Self::new(false, &[], &["connect"])
    }

    fn contexts(&self) -> Vec<RecordedContext> {
        lock(&self.contexts).clone()
    }

    fn consultations(&self) -> usize {
        self.consulted.load(Ordering::SeqCst)
    }
}

impl AuthorizationPolicy for TestPolicy {
    fn decide(&self, context: &RequestContext<'_>) -> Decision {
        self.consulted.fetch_add(1, Ordering::SeqCst);
        lock(&self.contexts).push(RecordedContext {
            method: context.method,
            principal: context.principal.to_owned(),
            operation: context.operation,
            connection_id: context.connection_id,
            statement_id: context.statement_id,
            connection_string: context.connection_string.map(str::to_owned),
        });
        if self.panic_on.contains(&context.operation.as_str()) {
            panic!("test policy panic");
        }
        if self.deny_all || self.deny.contains(&context.operation.as_str()) {
            Decision::deny("policy denial")
        } else {
            Decision::allow()
        }
    }
}

fn policy_config(
    pki: &TestPki,
    token: Option<&str>,
    principal: &str,
    policy: Arc<TestPolicy>,
) -> ServerConfig {
    ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: pki.server.clone(),
        token: token.map(AuthToken::new),
        idle_timeout: Duration::ZERO,
        principal: principal.to_owned(),
        policy: Some(policy),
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

fn run_with_policy(
    pki: &TestPki,
    token: Option<&str>,
    principal: &str,
    policy: Arc<TestPolicy>,
    with_identity: bool,
    requests: Vec<Request>,
) -> Vec<Response> {
    let bound = bind(
        policy_config(pki, token, principal, policy),
        Factory::new(&Arc::new(Metrics::default()), Mode::Echo),
    )
    .expect("bind");
    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, pki, with_identity).await;
            let mut responses = Vec::with_capacity(requests.len());
            for request in requests {
                responses.push(
                    call(&mut client, request, token)
                        .await
                        .expect("policy call"),
                );
            }
            drop(client);
            wait_live(&bound, 0).await;
            responses
        })
    })
}

fn connect_request(request_id: u64, connection_id: u64, connection_string: &str) -> Request {
    request(
        request_id,
        request::Body::Connect(ConnectRequest {
            connection_string: connection_string.to_owned(),
            connection_id,
            auth: None,
        }),
    )
}

fn prepare_request(request_id: u64, connection_id: u64, statement_id: u64) -> Request {
    request(
        request_id,
        request::Body::Prepare(PrepareRequest {
            connection_id,
            statement_id,
            query: "SELECT 1".to_owned(),
        }),
    )
}

fn get_info_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::GetInfo(GetInfoRequest {
            connection_id,
            info_type: 6,
        }),
    )
}

fn describe_param_request(request_id: u64, connection_id: u64, statement_id: u64) -> Request {
    request(
        request_id,
        request::Body::DescribeParam(DescribeParamRequest {
            connection_id,
            statement_id,
            parameter_number: 1,
        }),
    )
}

fn set_attribute_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::SetAttribute(SetAttributeRequest {
            connection_id,
            ..SetAttributeRequest::default()
        }),
    )
}

fn refresh_auth_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::RefreshAuth(RefreshAuthRequest {
            connection_id,
            auth: None,
        }),
    )
}

fn browse_connect_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::BrowseConnect(BrowseConnectRequest {
            connection_id,
            in_connection_string: "DSN=x".to_owned(),
            auth: None,
        }),
    )
}

fn auth_config_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::AuthConfig(AuthConfigRequest {
            connection_id,
            connection_string: "DSN=x".to_owned(),
        }),
    )
}

fn set_pos_request(request_id: u64, connection_id: u64, statement_id: u64) -> Request {
    request(
        request_id,
        request::Body::SetPos(SetPosRequest {
            connection_id,
            statement_id,
            ..SetPosRequest::default()
        }),
    )
}

fn more_results_request(request_id: u64, connection_id: u64, statement_id: u64) -> Request {
    request(
        request_id,
        request::Body::MoreResults(MoreResultsRequest {
            connection_id,
            statement_id,
            ..MoreResultsRequest::default()
        }),
    )
}

fn enumerate_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::Enumerate(EnumerateRequest {
            connection_id,
            ..EnumerateRequest::default()
        }),
    )
}

fn end_tran_request(request_id: u64, connection_id: u64) -> Request {
    request(
        request_id,
        request::Body::EndTran(flex_odbc_proto::EndTranRequest {
            connection_id,
            operation: flex_odbc_proto::EndTranOperation::Commit as i32,
        }),
    )
}

fn enumerate_reply(response: &Response) -> &EnumerateResponse {
    match &response.body {
        Some(response::Body::Enumerate(enumerate)) => enumerate,
        _ => panic!("expected an enumerate reply, got another body"),
    }
}

fn get_info_reply(response: &Response) -> &GetInfoResponse {
    match &response.body {
        Some(response::Body::GetInfo(info)) => info,
        _ => panic!("expected a get_info reply, got another body"),
    }
}

fn describe_param_reply(response: &Response) -> &DescribeParamResponse {
    match &response.body {
        Some(response::Body::DescribeParam(describe)) => describe,
        _ => panic!("expected a describe_param reply, got another body"),
    }
}

fn attribute_reply(response: &Response) -> &AttributeResponse {
    match &response.body {
        Some(response::Body::Attribute(attribute)) => attribute,
        _ => panic!("expected an attribute reply, got another body"),
    }
}

fn refresh_auth_reply(response: &Response) -> &RefreshAuthResponse {
    match &response.body {
        Some(response::Body::RefreshAuth(refresh)) => refresh,
        _ => panic!("expected a refresh_auth reply, got another body"),
    }
}

fn browse_connect_reply(response: &Response) -> &BrowseConnectResponse {
    match &response.body {
        Some(response::Body::BrowseConnect(browse)) => browse,
        _ => panic!("expected a browse_connect reply, got another body"),
    }
}

fn auth_config_reply(response: &Response) -> &AuthConfigResponse {
    match &response.body {
        Some(response::Body::AuthConfig(auth)) => auth,
        _ => panic!("expected an auth_config reply, got another body"),
    }
}

const DENIED: &str = "Request denied by the server authorization policy";

fn run_denied(pki: &TestPki, request: Request) -> Response {
    run_with_policy(
        pki,
        Some(TOKEN),
        "sidecar",
        TestPolicy::deny_all(),
        false,
        vec![request],
    )
    .remove(0)
}

#[test]
fn policy_allow_observes_identity_and_context() {
    // A bearer token only, with a custom principal.
    let token_pki = TestPki::generate();
    let token_policy = TestPolicy::allow_all();
    let responses = run_with_policy(
        &token_pki,
        Some(TOKEN),
        "service-a",
        Arc::clone(&token_policy),
        false,
        vec![
            connect_request(1, 5, "DSN=sentinel;UID=u;PWD=secret"),
            prepare_request(2, 5, 9),
            get_info_request(3, 5),
        ],
    );
    assert!(responses.iter().all(|response| operation(response).success));
    let contexts = token_policy.contexts();
    assert_eq!(contexts.len(), 3);
    assert_eq!(contexts[0].method, AuthMethod::BearerToken);
    assert_eq!(contexts[0].principal, "service-a");
    assert_eq!(contexts[0].operation, Operation::Connect);
    assert_eq!(contexts[0].connection_id, Some(5));
    assert_eq!(contexts[0].statement_id, None);
    assert_eq!(
        contexts[0].connection_string.as_deref(),
        Some("DSN=sentinel;UID=u;PWD=secret")
    );
    assert_eq!(contexts[1].operation, Operation::Prepare);
    assert_eq!(contexts[1].connection_id, Some(5));
    assert_eq!(contexts[1].statement_id, Some(9));
    assert_eq!(contexts[1].connection_string, None);
    assert_eq!(contexts[2].operation, Operation::GetInfo);
    assert_eq!(contexts[2].connection_id, Some(5));
    assert_eq!(contexts[2].statement_id, None);

    // A client CA only, with the default principal.
    let ca_pki = TestPki::generate().with_mutual_tls();
    let ca_policy = TestPolicy::allow_all();
    let responses = run_with_policy(
        &ca_pki,
        None,
        "sidecar",
        Arc::clone(&ca_policy),
        true,
        vec![connect_request(1, 6, "DSN=ca"), get_info_request(2, 6)],
    );
    assert!(responses.iter().all(|response| operation(response).success));
    let contexts = ca_policy.contexts();
    assert_eq!(contexts[0].method, AuthMethod::MutualTls);
    assert_eq!(contexts[0].principal, "sidecar");
    assert_eq!(contexts[0].connection_id, Some(6));
    assert_eq!(contexts[1].operation, Operation::GetInfo);

    // Both credentials.
    let both_pki = TestPki::generate().with_mutual_tls();
    let both_policy = TestPolicy::allow_all();
    run_with_policy(
        &both_pki,
        Some(TOKEN),
        "both",
        Arc::clone(&both_policy),
        true,
        vec![prepare_request(1, 7, 8)],
    );
    let contexts = both_policy.contexts();
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].method, AuthMethod::BearerTokenAndMutualTls);
    assert_eq!(contexts[0].principal, "both");
    assert_eq!(contexts[0].operation, Operation::Prepare);
    assert_eq!(contexts[0].connection_id, Some(7));
    assert_eq!(contexts[0].statement_id, Some(8));
    assert_eq!(contexts[0].connection_string, None);
}

#[test]
fn policy_deny_connect_returns_42000_operation_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, connect_request(7, 5, "DSN=x"));
    assert_eq!(response.request_id, 7);
    assert_eq!(response.protocol_version, 1);
    let operation = operation(&response);
    assert!(!operation.success);
    assert_eq!(operation.status, OperationStatus::Error as i32);
    assert_eq!(operation.sql_state, "42000");
    assert_eq!(operation.error_message, DENIED);
    assert_eq!(operation.connection_id, 0);
    assert!(operation.result.is_none());
    assert!(operation.page.is_none());
    assert!(operation.affected_rows.is_none());
}

#[test]
fn policy_deny_get_info_returns_42000_get_info_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, get_info_request(8, 5));
    let info = get_info_reply(&response);
    assert!(!info.success);
    assert_eq!(info.sql_state, "42000");
    assert_eq!(info.error_message, DENIED);
    assert!(info.value.is_none());
}

#[test]
fn policy_deny_describe_param_returns_42000_describe_param_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, describe_param_request(9, 5, 6));
    let describe = describe_param_reply(&response);
    assert!(!describe.success);
    assert_eq!(describe.sql_state, "42000");
    assert_eq!(describe.error_message, DENIED);
    assert!(describe.parameter.is_none());
}

#[test]
fn policy_deny_set_attribute_returns_42000_attribute_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, set_attribute_request(10, 5));
    let attribute = attribute_reply(&response);
    assert!(!attribute.success);
    assert_eq!(attribute.status, OperationStatus::Error as i32);
    assert_eq!(attribute.sql_state, "42000");
    assert_eq!(attribute.error_message, DENIED);
    assert!(attribute.value.is_none());
}

#[test]
fn policy_deny_refresh_auth_returns_42000_refresh_auth_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, refresh_auth_request(11, 5));
    let refresh = refresh_auth_reply(&response);
    assert!(!refresh.success);
    assert_eq!(refresh.sql_state, "42000");
    assert_eq!(refresh.error_message, DENIED);
}

#[test]
fn policy_denies_set_pos_with_42000() {
    let pki = TestPki::generate();
    let policy = TestPolicy::denying(&["set_pos"]);
    let responses = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        Arc::clone(&policy),
        false,
        vec![set_pos_request(5, 5, 9), prepare_request(5, 5, 9)],
    );
    let denied = operation(&responses[0]);
    assert!(!denied.success);
    assert_eq!(denied.status, OperationStatus::Error as i32);
    assert_eq!(denied.sql_state, "42000");
    assert_eq!(denied.error_message, DENIED);
    assert!(
        operation(&responses[1]).success,
        "the session stays usable after a denied set_pos"
    );
    assert_eq!(policy.consultations(), 2);
}

#[test]
fn policy_denies_more_results_with_42000() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, more_results_request(12, 5, 6));
    assert_eq!(response.request_id, 12);
    let operation = operation(&response);
    assert!(!operation.success);
    assert_eq!(operation.status, OperationStatus::Error as i32);
    assert_eq!(operation.sql_state, "42000");
    assert_eq!(operation.error_message, DENIED);
    assert!(operation.result.is_none());
    assert!(operation.page.is_none());
}

#[test]
fn policy_denies_enumerate_with_42000() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, enumerate_request(13, 5));
    let enumerate = enumerate_reply(&response);
    assert!(enumerate.supported);
    assert!(!enumerate.success);
    assert_eq!(enumerate.sql_state, "42000");
    assert_eq!(enumerate.error_message, DENIED);
    assert!(enumerate.names.is_empty());
    assert!(!enumerate.truncated);
}

#[test]
fn policy_denies_browse_connect_with_42000_browse_connect_reply() {
    let pki = TestPki::generate();
    let response = run_denied(&pki, browse_connect_request(14, 5));
    assert_eq!(response.request_id, 14);
    let browse = browse_connect_reply(&response);
    assert!(!browse.success);
    assert_eq!(browse.sql_state, "42000");
    assert_eq!(browse.error_message, DENIED);
    assert!(!browse.complete);
    assert!(browse.out_connection_string.is_empty());
    assert!(browse.diagnostics.is_empty());
}

#[test]
fn policy_browse_connect_refusal_never_exposes_basic_material() {
    const SENTINEL: &str = "browse-material-sentinel";
    let pki = TestPki::generate();
    let request = request(
        15,
        request::Body::BrowseConnect(BrowseConnectRequest {
            connection_id: 5,
            in_connection_string: "DSN=x".to_owned(),
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Basic(BasicAuth {
                    user: "alice".to_owned(),
                    password: SENTINEL.to_owned(),
                })),
            }),
        }),
    );
    let context = crate::authorization::request_context(
        AuthMethod::BearerToken,
        "sidecar",
        Operation::BrowseConnect,
        &request,
    );
    let audit = format_audit_line(&Decision::deny("policy denial"), &context);
    assert!(
        !audit.contains(SENTINEL),
        "audit line leaked the material: {audit}"
    );
    let rendered = format!("{context:?}");
    assert!(
        !rendered.contains(SENTINEL),
        "RequestContext Debug leaked the material: {rendered}"
    );
    assert_eq!(context.connection_string, Some("DSN=x"));

    let policy = TestPolicy::deny_all();
    let response = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        Arc::clone(&policy),
        false,
        vec![request],
    )
    .remove(0);
    assert_eq!(response.request_id, 15);
    let browse = browse_connect_reply(&response);
    assert!(!browse.success);
    assert_eq!(browse.sql_state, "42000");
    assert_eq!(browse.error_message, DENIED);
    assert!(!browse.complete);
    assert!(browse.out_connection_string.is_empty());
    assert!(browse.diagnostics.is_empty());
    let recorded = policy.contexts();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].connection_string.as_deref(), Some("DSN=x"));
    assert!(!format!("{recorded:?}").contains(SENTINEL));
}

#[test]
fn policy_rejects_a_none_body_with_invalid_argument() {
    let pki = TestPki::generate();
    let policy = TestPolicy::allow_all();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        policy_config(&pki, Some(TOKEN), "sidecar", Arc::clone(&policy)),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");
    let before = AUDIT_FORMAT_CALLS.load(Ordering::SeqCst);

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let error = call(
                &mut client,
                Request {
                    protocol_version: 1,
                    request_id: 1,
                    body: None,
                },
                Some(TOKEN),
            )
            .await
            .expect_err("a body-less request is rejected with a policy");
            assert_eq!(error.code(), Code::InvalidArgument);
            assert_eq!(error.message(), "the request carries no operation");
            drop(client);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(
        metrics.calls.load(Ordering::SeqCst),
        0,
        "the handler is not reached"
    );
    assert_eq!(policy.consultations(), 0);
    assert_eq!(AUDIT_FORMAT_CALLS.load(Ordering::SeqCst), before);
}

#[test]
fn without_policy_a_none_body_still_dispatches() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let response = call(
                &mut client,
                Request {
                    protocol_version: 1,
                    request_id: 1,
                    body: None,
                },
                Some(TOKEN),
            )
            .await
            .expect("without a policy the request dispatches");
            assert!(operation(&response).success);
            drop(client);
            wait_live(&bound, 0).await;
        });
    });
    assert_eq!(metrics.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn new_governed_operations_carry_their_context() {
    let pki = TestPki::generate();
    let policy = TestPolicy::allow_all();
    let responses = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        Arc::clone(&policy),
        false,
        vec![
            set_pos_request(1, 5, 9),
            more_results_request(2, 5, 9),
            enumerate_request(3, 6),
            end_tran_request(4, 7),
        ],
    );
    assert!(responses.iter().all(|response| operation(response).success));
    let contexts = policy.contexts();
    assert_eq!(contexts.len(), 4);
    assert_eq!(contexts[0].operation, Operation::SetPos);
    assert_eq!(contexts[0].connection_id, Some(5));
    assert_eq!(contexts[0].statement_id, Some(9));
    assert_eq!(contexts[1].operation, Operation::MoreResults);
    assert_eq!(contexts[1].connection_id, Some(5));
    assert_eq!(contexts[1].statement_id, Some(9));
    assert_eq!(contexts[2].operation, Operation::Enumerate);
    assert_eq!(contexts[2].connection_id, Some(6));
    assert_eq!(contexts[2].statement_id, None);
    assert_eq!(contexts[3].operation, Operation::EndTran);
    assert_eq!(contexts[3].connection_id, Some(7));
    assert_eq!(contexts[3].statement_id, None);
}

#[test]
fn request_context_debug_redacts_connection_string() {
    let connect = RequestContext {
        method: AuthMethod::BearerToken,
        principal: "sidecar",
        operation: Operation::Connect,
        connection_id: Some(7),
        statement_id: None,
        connection_string: Some("DSN=x;PWD=debug-sentinel"),
    };
    let rendered = format!("{connect:?}");
    assert_eq!(
        rendered,
        "RequestContext { method: BearerToken, principal: \"sidecar\", operation: Connect, connection_id: Some(7), statement_id: None, connection_string: Some(\"<redacted>\") }"
    );
    assert!(!rendered.contains("debug-sentinel"));

    let fetch = RequestContext {
        method: AuthMethod::MutualTls,
        principal: "sidecar",
        operation: Operation::Fetch,
        connection_id: Some(7),
        statement_id: Some(9),
        connection_string: None,
    };
    assert_eq!(
        format!("{fetch:?}"),
        "RequestContext { method: MutualTls, principal: \"sidecar\", operation: Fetch, connection_id: Some(7), statement_id: Some(9), connection_string: None }"
    );
}

#[test]
fn policy_deny_leaves_the_session_usable() {
    let pki = TestPki::generate();
    let policy = TestPolicy::denying(&["connect"]);
    let responses = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        Arc::clone(&policy),
        false,
        vec![connect_request(5, 5, "DSN=x"), prepare_request(5, 5, 9)],
    );
    assert!(!operation(&responses[0]).success);
    assert_eq!(operation(&responses[0]).sql_state, "42000");
    assert!(
        operation(&responses[1]).success,
        "the next allowed governed call reuses the denied request id"
    );
    assert_eq!(policy.consultations(), 2);
}

#[test]
fn exempt_entries_dispatch_without_policy() {
    let pki = TestPki::generate();
    let policy = TestPolicy::allow_all();
    let requests = vec![
        hello(1),
        alloc_env(2),
        free_env(3),
        request(4, request::Body::SetEnvAttr(Default::default())),
        request(5, request::Body::AllocConnect(Default::default())),
        request(6, request::Body::Disconnect(Default::default())),
        request(7, request::Body::FreeConnect(Default::default())),
        request(8, request::Body::FreeStmt(Default::default())),
        request(9, request::Body::FreeCursor(Default::default())),
        request(10, request::Body::AuthConfig(Default::default())),
        cancel(11, 99),
    ];
    let responses = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        Arc::clone(&policy),
        false,
        requests,
    );
    assert_eq!(
        policy.consultations(),
        0,
        "exempt entries never consult the policy"
    );
    assert!(policy.contexts().is_empty());
    for (index, response) in responses.iter().enumerate() {
        assert_eq!(response.request_id, index as u64 + 1);
    }
}

#[test]
fn without_policy_governed_requests_are_allowed() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let before = AUDIT_FORMAT_CALLS.load(Ordering::SeqCst);
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let responses = vec![
                call(&mut client, connect_request(1, 5, "DSN=x"), Some(TOKEN))
                    .await
                    .expect("connect"),
                call(&mut client, prepare_request(2, 5, 9), Some(TOKEN))
                    .await
                    .expect("prepare"),
                call(&mut client, get_info_request(3, 5), Some(TOKEN))
                    .await
                    .expect("get_info"),
            ];
            for response in &responses {
                assert!(operation(response).success);
            }
            drop(client);
            wait_live(&bound, 0).await;
        });
    });

    assert_eq!(
        AUDIT_FORMAT_CALLS.load(Ordering::SeqCst),
        before,
        "no policy writes no audit line"
    );
}

#[test]
fn policy_panic_fails_closed() {
    let pki = TestPki::generate();
    let response = run_with_policy(
        &pki,
        Some(TOKEN),
        "sidecar",
        TestPolicy::panicking(),
        false,
        vec![connect_request(1, 5, "DSN=x")],
    )
    .remove(0);
    assert!(!operation(&response).success);
    assert_eq!(operation(&response).sql_state, "42000");
}

#[test]
fn policy_audit_line_is_fixed_and_redacts_secrets() {
    let context = RequestContext {
        method: AuthMethod::BearerTokenAndMutualTls,
        principal: "cli ent\nname",
        operation: Operation::Connect,
        connection_id: Some(7),
        statement_id: None,
        connection_string: Some("DSN=sentinel;PWD=pem-key-bytes"),
    };
    let allow = format_audit_line(&Decision::allow(), &context);
    assert_eq!(
        allow,
        "flex-odbc-server authorization decision=allow principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=-"
    );
    let deny = format_audit_line(&Decision::deny("denied\tfor\rreason"), &context);
    assert_eq!(
        deny,
        "flex-odbc-server authorization decision=deny principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=denied?for?reason"
    );
    for secret in [
        "test-token",
        "DSN=sentinel",
        "pem-key-bytes",
        "BEGIN PRIVATE KEY",
    ] {
        assert!(!allow.contains(secret));
        assert!(!deny.contains(secret));
    }

    let empty = RequestContext {
        method: AuthMethod::BearerToken,
        principal: "",
        operation: Operation::GetInfo,
        connection_id: None,
        statement_id: None,
        connection_string: None,
    };
    assert_eq!(
        format_audit_line(&Decision::allow(), &empty),
        "flex-odbc-server authorization decision=allow principal=- method=bearer_token operation=get_info connection_id=- statement_id=- reason=-"
    );

    let long_principal = "p".repeat(200);
    let long_reason = "r".repeat(200);
    let long_context = RequestContext {
        method: AuthMethod::MutualTls,
        principal: &long_principal,
        operation: Operation::GetInfo,
        connection_id: None,
        statement_id: None,
        connection_string: None,
    };
    let line = format_audit_line(&Decision::deny(&long_reason), &long_context);
    assert_eq!(
        line,
        format!(
            "flex-odbc-server authorization decision=deny principal={} method=mutual_tls operation=get_info connection_id=- statement_id=- reason={}",
            "p".repeat(128),
            "r".repeat(128)
        )
    );
}

#[test]
fn unauthenticated_call_never_reaches_the_policy() {
    let pki = TestPki::generate();
    let policy = TestPolicy::allow_all();
    let bound = bind(
        policy_config(&pki, Some(TOKEN), "sidecar", Arc::clone(&policy)),
        Factory::new(&Arc::new(Metrics::default()), Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let missing = call(&mut client, connect_request(1, 5, "DSN=x"), None)
                .await
                .expect_err("a missing token is unauthenticated");
            assert_eq!(missing.code(), Code::Unauthenticated);
            let wrong = call(
                &mut client,
                connect_request(2, 5, "DSN=x"),
                Some("wrong-token"),
            )
            .await
            .expect_err("a wrong token is unauthenticated");
            assert_eq!(wrong.code(), Code::Unauthenticated);
            assert!(policy.contexts().is_empty());

            let allowed = call(&mut client, connect_request(3, 5, "DSN=x"), Some(TOKEN))
                .await
                .expect("the authenticated call dispatches");
            assert!(operation(&allowed).success);
            assert_eq!(policy.consultations(), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

// --- resource bounds ------------------------------------------------------

#[test]
fn server_config_defaults_are_pinned() {
    assert_eq!(DEFAULT_MAX_CONNECTIONS, 64);
    assert_eq!(DEFAULT_MAX_CONCURRENT_STREAMS, 16);
    assert_eq!(DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION, 8);
    assert_eq!(DEFAULT_TCP_KEEPALIVE, Duration::from_secs(60));
    assert_eq!(DEFAULT_HTTP2_KEEPALIVE_INTERVAL, Duration::from_secs(30));
    assert_eq!(DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, Duration::from_secs(10));
    assert_eq!(DEFAULT_CONNECTED_IDLE_TIMEOUT, Duration::from_secs(3600));
    assert_eq!(DEFAULT_CALL_TIMEOUT, Duration::ZERO);
}

#[test]
fn unsupported_protocol_version_is_rejected_before_dispatch() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            for version in [0u32, 2] {
                let mut request = alloc_env(1);
                request.protocol_version = version;
                let error = call_bounded(&mut client, request, Some(TOKEN))
                    .await
                    .expect_err("an unsupported protocol version is a protocol error");
                assert_eq!(error.code(), Code::FailedPrecondition);
                assert!(
                    error.message().contains("unsupported protocol_version"),
                    "unexpected message: {}",
                    error.message()
                );
            }
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                0,
                "the handler must not run for an unsupported protocol version"
            );

            let ok = call_bounded(&mut client, alloc_env(2), Some(TOKEN))
                .await
                .expect("version 1 dispatches");
            assert!(operation(&ok).success);
            assert_eq!(metrics.calls.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn repeated_hello_on_the_same_channel_is_rejected() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let first = call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("the first hello succeeds");
            assert!(matches!(first.body, Some(response::Body::Hello(_))));

            let repeated = call_bounded(&mut client, hello(2), Some(TOKEN))
                .await
                .expect_err("a repeated hello is rejected");
            assert_eq!(repeated.code(), Code::FailedPrecondition);
            assert_eq!(
                metrics.calls.load(Ordering::SeqCst),
                1,
                "the repeated hello must not reach the handler"
            );

            let later = call_bounded(&mut client, alloc_env(3), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn concurrent_hello_burst_runs_at_most_one_hello() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockHello, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first =
                tokio::spawn(async move { call_bounded(&mut worker, hello(1), Some(TOKEN)).await });
            started_rx
                .recv_timeout(WAIT)
                .expect("the first hello did not start");

            let second = tokio::time::timeout(WAIT, call(&mut client, hello(2), Some(TOKEN))).await;
            let calls_while_gated = metrics.calls.load(Ordering::SeqCst);
            gate.release();
            let first = first
                .await
                .expect("the first hello task")
                .expect("the first hello succeeds");
            assert!(matches!(first.body, Some(response::Body::Hello(_))));

            let second = second.expect("a concurrent hello must be rejected promptly");
            let error = second.expect_err("a concurrent hello must not reach the handler");
            assert_eq!(error.code(), Code::FailedPrecondition);
            assert_eq!(calls_while_gated, 1, "at most one hello may run");

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn max_connections_caps_live_sessions() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 1;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;
            let first_hello = call_bounded(&mut first, hello(1), Some(TOKEN))
                .await
                .expect("the first client hello succeeds");
            assert!(matches!(first_hello.body, Some(response::Body::Hello(_))));
            wait_live(&bound, 1).await;
            assert_eq!(metrics.creates.load(Ordering::SeqCst), 1);

            let mut second = connect(addr, &pki, false).await;
            let refused = call_bounded(&mut second, hello(2), Some(TOKEN))
                .await
                .expect_err("a second session over the cap is refused");
            assert_eq!(refused.code(), Code::ResourceExhausted);
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                1,
                "create_session must not run over the cap"
            );
            assert_eq!(bound.live_connections(), 1);

            drop(first);
            wait_live(&bound, 0).await;

            let mut third = connect(addr, &pki, false).await;
            let third_hello = call_bounded(&mut third, hello(3), Some(TOKEN))
                .await
                .expect("a new client succeeds after the first closes");
            assert!(matches!(third_hello.body, Some(response::Body::Hello(_))));
            wait_live(&bound, 1).await;
            assert_eq!(metrics.creates.load(Ordering::SeqCst), 2);

            drop(second);
            drop(third);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn zero_max_connections_is_unlimited() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 0;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;
            let mut second = connect(addr, &pki, false).await;
            call_bounded(&mut first, hello(1), Some(TOKEN))
                .await
                .expect("first hello");
            call_bounded(&mut second, hello(2), Some(TOKEN))
                .await
                .expect("second hello");
            wait_live(&bound, 2).await;
            drop(first);
            drop(second);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn pre_auth_connections_are_capped_at_max_connections() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 1;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let first = connect(addr, &pki, false).await;

            let second = try_connect(addr, &pki, false).await;
            assert!(
                second.is_err(),
                "a second pre-auth connection over the cap must be refused at accept"
            );

            drop(first);
            let after_close = connect_within_wait(addr, &pki).await;
            drop(after_close);
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                0,
                "a refused pre-auth connection creates no session"
            );
        });
    });
}

#[test]
fn first_authorized_call_releases_pre_auth_slot() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 1;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;
            let first_hello = call_bounded(&mut first, hello(1), Some(TOKEN))
                .await
                .expect("the first client hello succeeds");
            assert!(matches!(first_hello.body, Some(response::Body::Hello(_))));
            wait_live(&bound, 1).await;

            let mut second = connect(addr, &pki, false).await;
            let refused = call_bounded(&mut second, hello(2), Some(TOKEN))
                .await
                .expect_err("the live-session cap refuses the second session");
            assert_eq!(refused.code(), Code::ResourceExhausted);

            let _third = connect(addr, &pki, false).await;

            drop(second);
            drop(_third);
            drop(first);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn unauthenticated_hello_does_not_release_pre_auth_slot() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 1;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut first = connect(addr, &pki, false).await;

            let missing = call_bounded(&mut first, hello(1), None)
                .await
                .expect_err("a hello without a token is unauthenticated");
            assert_eq!(missing.code(), Code::Unauthenticated);

            let wrong = call_bounded(&mut first, hello(2), Some("wrong-token"))
                .await
                .expect_err("a hello with a wrong token is unauthenticated");
            assert_eq!(wrong.code(), Code::Unauthenticated);

            let second = try_connect(addr, &pki, false).await;
            assert!(
                second.is_err(),
                "an unauthenticated call must not release the pre-auth slot"
            );
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                0,
                "an unauthenticated call creates no session"
            );

            drop(first);
            let after_close = connect_within_wait(addr, &pki).await;
            drop(after_close);
        });
    });
}

#[test]
fn zero_max_connections_allows_unlimited_pre_auth_connections() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_connections = 0;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut clients = Vec::new();
            for _ in 0..4 {
                clients.push(connect(addr, &pki, false).await);
            }
            assert_eq!(clients.len(), 4);
            drop(clients);
        });
    });
}

#[test]
fn idle_timeout_closes_pre_auth_connection_and_frees_slot() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::from_millis(100));
    cfg.max_connections = 1;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let first = connect(addr, &pki, false).await;

            let after_idle = connect_within_wait(addr, &pki).await;
            drop(first);
            drop(after_idle);
        });
    });
}

#[test]
fn unauthenticated_call_creates_no_session() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let missing = call_bounded(&mut client, hello(1), None)
                .await
                .expect_err("a missing token is unauthenticated");
            assert_eq!(missing.code(), Code::Unauthenticated);
            let wrong = call_bounded(&mut client, hello(2), Some("wrong-token"))
                .await
                .expect_err("a wrong token is unauthenticated");
            assert_eq!(wrong.code(), Code::Unauthenticated);
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                0,
                "no session before authentication"
            );
            assert_eq!(bound.live_connections(), 0);

            let ok = call_bounded(&mut client, hello(3), Some(TOKEN))
                .await
                .expect("the authenticated hello creates the session");
            assert!(matches!(ok.body, Some(response::Body::Hello(_))));
            wait_live(&bound, 1).await;
            assert_eq!(metrics.creates.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn failed_tls_handshake_creates_no_session() {
    let pki = TestPki::generate().with_mutual_tls();
    let metrics = Arc::new(Metrics::default());
    let bound = bind(
        config(&pki, None, Duration::ZERO),
        Factory::new(&metrics, Mode::Echo),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            match try_connect(addr, &pki, false).await {
                Err(_) => {}
                Ok(mut client) => {
                    let result = tokio::time::timeout(
                        WAIT,
                        client.call(flex_odbc_proto::tonic::Request::new(hello(1))),
                    )
                    .await;
                    if let Ok(Ok(_)) = result {
                        panic!("a client without a certificate must not dispatch");
                    }
                }
            }
            assert_eq!(
                metrics.creates.load(Ordering::SeqCst),
                0,
                "a failed TLS handshake creates no session"
            );
            assert_eq!(bound.live_connections(), 0);

            let mut client = connect(addr, &pki, true).await;
            call_bounded(&mut client, hello(2), None)
                .await
                .expect("the minted client certificate dispatches");
            wait_live(&bound, 1).await;
            assert_eq!(metrics.creates.load(Ordering::SeqCst), 1);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

fn run_concurrency_limit_case(pki: &TestPki, cfg: ServerConfig) {
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            // Count only the data calls below; hello already reached the handler.
            metrics.calls.store(0, Ordering::SeqCst);

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_bounded(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the first call did not start");

            let mut second_client = client.clone();
            let second = tokio::spawn(async move {
                call_bounded(&mut second_client, prepare_request(3, 1, 1), Some(TOKEN)).await
            });
            tokio::time::sleep(Duration::from_millis(300)).await;
            let finished_early = second.is_finished();
            let calls_while_gated = metrics.calls.load(Ordering::SeqCst);
            gate.release();

            let first = first
                .await
                .expect("the first call task")
                .expect("the first call answers");
            assert!(operation(&first).success);
            let second = tokio::time::timeout(WAIT, second)
                .await
                .expect("the second call completes after the first")
                .expect("the second call task");
            assert_eq!(
                calls_while_gated, 1,
                "the second call must not reach the handler while the first is in flight"
            );
            if finished_early {
                let status = second.expect_err("a transport refusal is a gRPC status");
                assert_eq!(status.code(), Code::ResourceExhausted);
            } else {
                let response = second.expect("the queued second call answers");
                assert!(
                    operation(&response).success,
                    "the queued second call runs after the first completes"
                );
                assert_eq!(metrics.calls.load(Ordering::SeqCst), 2);
            }

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn concurrency_limit_per_connection_serializes_calls() {
    let pki = TestPki::generate();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.concurrency_limit_per_connection = 1;
    run_concurrency_limit_case(&pki, cfg);
}

#[test]
fn max_concurrent_streams_serializes_calls() {
    let pki = TestPki::generate();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.max_concurrent_streams = 1;
    run_concurrency_limit_case(&pki, cfg);
}

#[test]
fn keepalive_settings_are_accepted() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.tcp_keepalive = Duration::ZERO;
    cfg.http2_keepalive_interval = Duration::ZERO;
    cfg.http2_keepalive_timeout = Duration::ZERO;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            let reply = call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            assert!(matches!(reply.body, Some(response::Body::Hello(_))));
            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn connected_session_is_reaped_after_the_connected_idle_timeout() {
    let cap = Duration::from_millis(100);
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.connected_idle_timeout = cap;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            call_bounded(&mut client, alloc_connect(2), Some(TOKEN))
                .await
                .expect("alloc_connect");
            call_bounded(&mut client, connect_request(3, 1, "csv"), Some(TOKEN))
                .await
                .expect("connect");
            wait_live(&bound, 1).await;

            wait_live(&bound, 0).await;
        });
    });
    assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn connected_session_activity_resets_the_connected_idle_timer() {
    let cap = Duration::from_millis(200);
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.connected_idle_timeout = cap;
    let bound = bind(cfg, Factory::new(&metrics, Mode::Echo)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            call_bounded(&mut client, alloc_connect(2), Some(TOKEN))
                .await
                .expect("alloc_connect");
            call_bounded(&mut client, connect_request(3, 1, "csv"), Some(TOKEN))
                .await
                .expect("connect");
            wait_live(&bound, 1).await;

            tokio::time::sleep(cap / 2).await;
            call_bounded(&mut client, get_info_request(4, 1), Some(TOKEN))
                .await
                .expect("activity");
            tokio::time::sleep(cap / 2).await;
            assert_eq!(
                bound.live_connections(),
                1,
                "activity resets the connected idle timer"
            );
            assert_eq!(metrics.closes.load(Ordering::SeqCst), 0);

            wait_live(&bound, 0).await;
        });
    });
    assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn connected_session_is_not_reaped_while_a_call_is_in_flight() {
    let cap = Duration::from_millis(100);
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.connected_idle_timeout = cap;
    let bound = bind(cfg, Factory::with_gate(&metrics, Mode::BlockGetInfo, &gate)).expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");
            call_bounded(&mut client, alloc_connect(2), Some(TOKEN))
                .await
                .expect("alloc_connect");
            call_bounded(&mut client, connect_request(3, 1, "csv"), Some(TOKEN))
                .await
                .expect("connect");
            wait_live(&bound, 1).await;

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let task = tokio::spawn(async move {
                call_bounded(&mut worker, get_info_request(4, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            tokio::time::sleep(cap * 3).await;
            let live_while_gated = bound.live_connections();
            let closes_while_gated = metrics.closes.load(Ordering::SeqCst);

            gate.release();
            task.await
                .expect("the in-flight task")
                .expect("the in-flight call");
            assert_eq!(live_while_gated, 1, "an in-flight call must not be reaped");
            assert_eq!(closes_while_gated, 0);
            wait_live(&bound, 0).await;
        });
    });
    assert_eq!(metrics.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn closing_slot_rejects_new_calls_and_dispatch() {
    let metrics = Arc::new(Metrics::default());
    let slot = Arc::new(SessionSlot::new(Box::new(TestSession {
        id: 1,
        metrics: Arc::clone(&metrics),
        mode: Mode::Echo,
        gate: Gate::new(),
        panicked: false,
        pending_token: None,
        connected: 0,
    })));

    // Age the slot past a 1 ms idle limit so the reaper can claim it. The
    // bounded sleep only advances the activity timestamp.
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        slot.begin_idle_close(Duration::from_millis(1), Duration::ZERO),
        "the idle reaper claims the idle slot"
    );
    assert!(
        matches!(slot.begin_call(1, true), Err(BeginCallError::Closing)),
        "a call after the idle-close claim is rejected as closing"
    );
    assert!(
        matches!(slot.ensure_session(), Err(EnsureSessionError::Closed)),
        "a lazy session is not created on a closing slot"
    );

    let config = Arc::new(ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: TlsIdentity {
            cert_pem: Vec::new(),
            key_pem: Vec::new(),
            client_ca_pem: None,
        },
        token: None,
        idle_timeout: Duration::ZERO,
        principal: "test".to_owned(),
        policy: None,
        advertise_cancel: false,
        max_connections: 0,
        max_concurrent_streams: 0,
        concurrency_limit_per_connection: 0,
        tcp_keepalive: Duration::ZERO,
        http2_keepalive_interval: Duration::ZERO,
        http2_keepalive_timeout: Duration::ZERO,
        connected_idle_timeout: Duration::ZERO,
        call_timeout: Duration::ZERO,
    });
    let service = SidecarService::new(Arc::clone(&slot), config);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("the test runtime");
    let status = runtime.block_on(async {
        tokio::time::timeout(WAIT, service.call(TonicRequest::new(hello(1))))
            .await
            .expect("dispatch on a closing slot answers within WAIT")
            .expect_err("dispatch on a closing slot is rejected")
    });
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert_eq!(status.message(), "the sidecar session is closed");
    assert_eq!(
        metrics.calls.load(Ordering::SeqCst),
        0,
        "the handler never runs on a closing slot"
    );
}

#[test]
fn server_call_deadline_answers_hyt00_and_keeps_the_slot_busy() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.call_timeout = Duration::from_millis(100);
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_bounded(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let first = tokio::time::timeout(Duration::from_millis(800), first).await;

            let second = tokio::time::timeout(
                WAIT,
                call(&mut client, prepare_request(3, 1, 1), Some(TOKEN)),
            )
            .await;
            gate.release();
            let first = first
                .expect("the server deadline did not answer within 800 ms")
                .expect("the first call task")
                .expect("the first call answers");
            let second = second
                .expect("a second data request must answer while the handler runs")
                .expect("the second data request answers");
            let first_operation = operation(&first);
            assert!(!first_operation.success);
            assert_eq!(first_operation.sql_state, "HYT00");
            assert_eq!(operation(&second).sql_state, "HY010");

            let later = tokio::time::timeout(WAIT, async {
                let mut request_id = 4;
                loop {
                    let reply = call(&mut client, alloc_env(request_id), Some(TOKEN))
                        .await
                        .expect("alloc_env answers");
                    if operation(&reply).success {
                        break reply;
                    }
                    request_id += 1;
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn server_call_deadline_wins_over_a_longer_grpc_timeout() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.call_timeout = Duration::from_millis(100);
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_with_grpc_timeout(&mut worker, prepare_request(2, 1, 1), Some(TOKEN), "10S")
                    .await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let first = tokio::time::timeout(Duration::from_millis(800), first).await;
            gate.release();
            let first = first
                .expect("the server deadline did not win over the longer grpc-timeout")
                .expect("the first call task")
                .expect("the first call answers");
            assert_eq!(operation(&first).sql_state, "HYT00");

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn zero_call_timeout_disables_the_server_deadline() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.call_timeout = Duration::ZERO;
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_bounded(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            tokio::time::sleep(Duration::from_millis(300)).await;
            let finished_early = first.is_finished();
            gate.release();
            let first = first
                .await
                .expect("the first call task")
                .expect("the first call answers");
            assert!(
                !finished_early,
                "a zero call timeout disables the server deadline"
            );
            assert!(operation(&first).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn cancel_of_browse_connect_reports_hy008_browse_connect_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let original = tokio::spawn(async move {
                call(&mut worker, browse_connect_request(2, 5), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let cancelled = call(&mut client, cancel(3, 2), Some(TOKEN))
                .await
                .expect("cancel reply");
            let cancel = cancel_response(&cancelled);
            assert!(cancel.accepted);
            assert!(cancel.success);

            let original = original
                .await
                .expect("the original call task")
                .expect("the cancelled browse_connect answers");
            gate.release();
            let browse = browse_connect_reply(&original);
            assert!(!browse.success);
            assert_eq!(browse.sql_state, "HY008");
            assert!(!browse.complete);
            assert!(browse.out_connection_string.is_empty());
            assert!(browse.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn busy_browse_connect_reports_hy010_browse_connect_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let second = tokio::time::timeout(
                WAIT,
                call(&mut client, browse_connect_request(3, 5), Some(TOKEN)),
            )
            .await;
            gate.release();
            let first = first
                .await
                .expect("the first call task")
                .expect("the first call answers");
            assert!(operation(&first).success);
            let second = second
                .expect("a second data request must not block behind the first")
                .expect("the second data request answers");
            let browse = browse_connect_reply(&second);
            assert!(!browse.success);
            assert_eq!(browse.sql_state, "HY010");
            assert!(!browse.complete);
            assert!(browse.out_connection_string.is_empty());
            assert!(browse.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn browse_connect_deadline_reports_hyt00_browse_connect_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.call_timeout = Duration::from_millis(100);
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_bounded(&mut worker, browse_connect_request(2, 5), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let first = tokio::time::timeout(Duration::from_millis(800), first).await;
            gate.release();
            let first = first
                .expect("the server deadline did not answer within 800 ms")
                .expect("the first call task")
                .expect("the first call answers");
            let browse = browse_connect_reply(&first);
            assert!(!browse.success);
            assert_eq!(browse.sql_state, "HYT00");
            assert!(!browse.complete);
            assert!(browse.out_connection_string.is_empty());
            assert!(browse.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn busy_auth_config_reports_hy010_auth_config_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call(&mut worker, prepare_request(2, 1, 1), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let second = tokio::time::timeout(
                WAIT,
                call(&mut client, auth_config_request(3, 5), Some(TOKEN)),
            )
            .await;
            gate.release();
            let first = first
                .await
                .expect("the first call task")
                .expect("the first call answers");
            assert!(operation(&first).success);
            let second = second
                .expect("a second data request must not block behind the first")
                .expect("the second data request answers");
            let auth = auth_config_reply(&second);
            assert!(!auth.success);
            assert_eq!(auth.sql_state, "HY010");
            assert!(auth.methods.is_empty());
            assert!(auth.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn cancel_of_auth_config_reports_hy008_auth_config_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let bound = bind(
        config(&pki, Some(TOKEN), Duration::ZERO),
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let original = tokio::spawn(async move {
                call(&mut worker, auth_config_request(2, 5), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let cancelled = call(&mut client, cancel(3, 2), Some(TOKEN))
                .await
                .expect("cancel reply");
            let cancel = cancel_response(&cancelled);
            assert!(cancel.accepted);
            assert!(cancel.success);

            let original = original
                .await
                .expect("the original call task")
                .expect("the cancelled auth_config answers");
            gate.release();
            let auth = auth_config_reply(&original);
            assert!(!auth.success);
            assert_eq!(auth.sql_state, "HY008");
            assert!(auth.methods.is_empty());
            assert!(auth.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn auth_config_deadline_reports_hyt00_auth_config_reply() {
    let pki = TestPki::generate();
    let metrics = Arc::new(Metrics::default());
    let gate = Gate::new();
    let mut cfg = config(&pki, Some(TOKEN), Duration::ZERO);
    cfg.call_timeout = Duration::from_millis(100);
    let bound = bind(
        cfg,
        Factory::with_gate(&metrics, Mode::BlockOperations, &gate),
    )
    .expect("bind");

    with_server(&bound, |addr| {
        client_runtime().block_on(async {
            let mut client = connect(addr, &pki, false).await;
            call_bounded(&mut client, hello(1), Some(TOKEN))
                .await
                .expect("hello");

            let (started_tx, started_rx) = std::sync::mpsc::channel();
            gate.watch(started_tx);
            let mut worker = client.clone();
            let first = tokio::spawn(async move {
                call_bounded(&mut worker, auth_config_request(2, 5), Some(TOKEN)).await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");

            let first = tokio::time::timeout(Duration::from_millis(800), first).await;
            gate.release();
            let first = first
                .expect("the server deadline did not answer within 800 ms")
                .expect("the first call task")
                .expect("the first call answers");
            let auth = auth_config_reply(&first);
            assert!(!auth.success);
            assert_eq!(auth.sql_state, "HYT00");
            assert!(auth.methods.is_empty());
            assert!(auth.diagnostics.is_empty());

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

// --- PRF025-server-blocking-pool-calls: per-call blocking-pool dispatch measurement ----------------------

/// A minimal server config for tests that drive `SidecarService` directly:
/// no token, no policy, no call timeout, and no TLS identity.
fn bare_config() -> Arc<ServerConfig> {
    Arc::new(ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: TlsIdentity {
            cert_pem: Vec::new(),
            key_pem: Vec::new(),
            client_ca_pem: None,
        },
        token: None,
        idle_timeout: Duration::ZERO,
        principal: "test".to_owned(),
        policy: None,
        advertise_cancel: false,
        max_connections: 0,
        max_concurrent_streams: 0,
        concurrency_limit_per_connection: 0,
        tcp_keepalive: Duration::ZERO,
        http2_keepalive_interval: Duration::ZERO,
        http2_keepalive_timeout: Duration::ZERO,
        connected_idle_timeout: Duration::ZERO,
        call_timeout: Duration::ZERO,
    })
}

/// Nearest-rank p50 and p95 of `samples` in nanoseconds.
fn percentiles(samples: &[u128]) -> (u128, u128) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let rank = |percent: usize| sorted[(sorted.len() * percent).div_ceil(100) - 1];
    (rank(50), rank(95))
}

/// PRF025-server-blocking-pool-calls measurement: per-call cost of the full server dispatch (begin_call +
/// spawn_blocking + oneshot + select), of the handler call alone, and of a
/// bare blocking-pool round-trip. No timing bounds are asserted: the printed
/// p50/p95 numbers are the measurement, and only structural facts are checked.
#[test]
fn p25_measures_blocking_pool_dispatch_cost() {
    const ITERATIONS: usize = 2000;
    let metrics = Arc::new(Metrics::default());
    let slot = Arc::new(SessionSlot::new(Box::new(TestSession {
        id: 1,
        metrics: Arc::clone(&metrics),
        mode: Mode::Echo,
        gate: Gate::new(),
        panicked: false,
        pending_token: None,
        connected: 0,
    })));
    let service = SidecarService::new(Arc::clone(&slot), bare_config());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the test runtime");

    let (dispatch_samples, handler_samples, blocking_samples) = runtime.block_on(async {
        let mut next_id = 1u64;

        let mut dispatch_samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let id = next_id;
            next_id += 1;
            let request = TonicRequest::new(alloc_env(id));
            let started = Instant::now();
            service.call(request).await.expect("dispatch answers");
            dispatch_samples.push(started.elapsed().as_nanos());
        }

        let mut handler_samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let id = next_id;
            next_id += 1;
            let request = alloc_env(id);
            let started = Instant::now();
            let outcome = slot.run_call(request, CancelToken::default());
            assert!(matches!(outcome, CallOutcome::Reply(_)));
            handler_samples.push(started.elapsed().as_nanos());
        }

        let mut blocking_samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            tokio::task::spawn_blocking(|| ()).await.expect("join");
            blocking_samples.push(started.elapsed().as_nanos());
        }

        (dispatch_samples, handler_samples, blocking_samples)
    });

    assert_eq!(dispatch_samples.len(), ITERATIONS);
    assert_eq!(handler_samples.len(), ITERATIONS);
    assert_eq!(blocking_samples.len(), ITERATIONS);
    assert_eq!(
        metrics.calls.load(Ordering::SeqCst),
        2 * ITERATIONS,
        "the handler ran once per dispatched call and per direct call"
    );

    for (label, samples) in [
        ("dispatch", dispatch_samples.as_slice()),
        ("handler_only", handler_samples.as_slice()),
        ("spawn_blocking", blocking_samples.as_slice()),
    ] {
        let (p50, p95) = percentiles(samples);
        eprintln!("PRF025-server-blocking-pool-calls bench {label}: p50={p50} ns p95={p95} ns");
    }
}

/// A handler that records the thread it ran on. Used to pin the invariant
/// that justifies keeping `spawn_blocking`: the synchronous
/// `SessionHandler::call` runs off the async worker thread.
struct ThreadProbeSession {
    handler_thread: Arc<std::sync::Mutex<Option<std::thread::ThreadId>>>,
    calls: Arc<AtomicUsize>,
}

impl SessionHandler for ThreadProbeSession {
    fn call(&mut self, request: Request, _token: CancelToken) -> SessionReply {
        *lock(&self.handler_thread) = Some(std::thread::current().id());
        self.calls.fetch_add(1, Ordering::SeqCst);
        SessionReply {
            response: operation_success(request.request_id),
            close: false,
        }
    }
}

/// PRF025-server-blocking-pool-calls invariant: the synchronous handler runs on a blocking-pool thread, not
/// on the async worker thread that dispatched the call.
#[test]
fn handler_runs_on_a_blocking_pool_thread_not_the_async_worker() {
    let handler_thread = Arc::new(std::sync::Mutex::new(None));
    let calls = Arc::new(AtomicUsize::new(0));
    let slot = Arc::new(SessionSlot::new(Box::new(ThreadProbeSession {
        handler_thread: Arc::clone(&handler_thread),
        calls: Arc::clone(&calls),
    })));
    let service = SidecarService::new(slot, bare_config());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the test runtime");

    let async_thread = runtime.block_on(async {
        tokio::spawn(async move {
            let async_thread = std::thread::current().id();
            service
                .call(TonicRequest::new(alloc_env(1)))
                .await
                .expect("dispatch answers");
            async_thread
        })
        .await
        .expect("the dispatch task")
    });

    let handler_thread = lock(&handler_thread).expect("the handler ran");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the handler ran once");
    assert_ne!(
        handler_thread, async_thread,
        "the synchronous handler must run on a blocking-pool thread, not the async worker"
    );
}
