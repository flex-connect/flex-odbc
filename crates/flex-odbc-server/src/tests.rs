//! Server SDK tests: TLS, auth, sessions, cancel, idle, and bounds.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::Code;
use flex_odbc_proto::{
    CancelRequest, HelloRequest, HelloResponse, OperationResponse, OperationStatus, Request,
    Response, request, response,
};
use prost::Message;

use crate::test_support::{TestPki, WAIT, call, client_runtime, connect, try_connect, with_server};
use crate::{
    AuthToken, BoundServer, DEFAULT_IDLE_TIMEOUT, MAX_MESSAGE_SIZE, ServerConfig, ServerError,
    SessionFactory, SessionHandler, SessionReply, TlsIdentity, bind,
};

const TOKEN: &str = "test-token";

// --- test application -----------------------------------------------------

#[derive(Default)]
struct Metrics {
    creates: AtomicUsize,
    calls: AtomicUsize,
    closes: AtomicUsize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Echo,
    PanicOnce,
    BlockOperations,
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
            let _ = sender.send(());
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
        })
    }
}

struct TestSession {
    id: usize,
    metrics: Arc<Metrics>,
    mode: Mode,
    gate: Arc<Gate>,
    panicked: bool,
}

impl SessionHandler for TestSession {
    fn call(&mut self, request: Request) -> SessionReply {
        self.metrics.calls.fetch_add(1, Ordering::SeqCst);
        let request_id = request.request_id;

        if matches!(request.body, Some(request::Body::Hello(_))) {
            return SessionReply {
                response: reply(
                    request_id,
                    response::Body::Hello(HelloResponse {
                        version: 1,
                        implementation: format!("test-session-{}", self.id),
                        supports_cancel: false,
                        supports_auth_material: false,
                        supports_auth_config: false,
                        supports_static_cursor: false,
                        supports_auth_refresh: false,
                    }),
                ),
                close: false,
            };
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

        if self.mode == Mode::BlockOperations {
            self.gate.wait();
        }

        SessionReply {
            response: operation_success(request_id),
            close: false,
        }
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
            supports_static_cursor: false,
            supports_auth_refresh: false,
        }),
    )
}

fn alloc_env(request_id: u64) -> Request {
    request(request_id, request::Body::AllocEnv(Default::default()))
}

fn free_env(request_id: u64) -> Request {
    request(request_id, request::Body::FreeEnv(Default::default()))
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
        other => panic!("expected an operation reply, got {other:?}"),
    }
}

fn hello_response(response: &Response) -> &HelloResponse {
    match &response.body {
        Some(response::Body::Hello(hello)) => hello,
        other => panic!("expected a hello reply, got {other:?}"),
    }
}

fn cancel_response(response: &Response) -> &flex_odbc_proto::CancelResponse {
    match &response.body {
        Some(response::Body::Cancel(cancel)) => cancel,
        other => panic!("expected a cancel reply, got {other:?}"),
    }
}

fn config(pki: &TestPki, token: Option<&str>, idle_timeout: Duration) -> ServerConfig {
    ServerConfig {
        bind: "127.0.0.1:0".parse().expect("loopback address"),
        tls: pki.server.clone(),
        token: token.map(AuthToken::new),
        idle_timeout,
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

            gate.release();
            let later = call(&mut client, alloc_env(4), Some(TOKEN))
                .await
                .expect("the session stays usable");
            assert!(operation(&later).success);

            drop(client);
            wait_live(&bound, 0).await;
        });
    });
}

#[test]
fn cancel_for_a_completed_request_is_hy008_not_accepted() {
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

            let cancelled = call(&mut client, cancel(2, 1), Some(TOKEN))
                .await
                .expect("cancel reply");
            let cancel = cancel_response(&cancelled);
            assert!(cancel.accepted);
            assert!(!cancel.success);
            assert_eq!(cancel.sql_state, "HY008");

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
fn client_cancellation_removes_the_in_flight_entry() {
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
            let mut dropped = client.clone();
            let task = tokio::spawn(async move {
                tokio::time::timeout(
                    Duration::from_millis(50),
                    call(&mut dropped, alloc_env(2), Some(TOKEN)),
                )
                .await
            });
            started_rx
                .recv_timeout(WAIT)
                .expect("the handler did not start");
            let dropped = task.await.expect("the dropped call task");
            assert!(dropped.is_err(), "the client deadline should drop the call");

            let mut cancelled = false;
            for request_id in 10..200 {
                let reply = call(&mut client, cancel(request_id, 2), Some(TOKEN))
                    .await
                    .expect("cancel reply");
                let cancel = cancel_response(&reply);
                if !cancel.success {
                    assert_eq!(cancel.sql_state, "HY008");
                    cancelled = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(cancelled, "the dropped call must leave the in-flight map");

            gate.release();
            let later = call(&mut client, alloc_env(300), Some(TOKEN))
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
    };
    assert!(!format!("{config:?}").contains("s3cret-token"));
    let error = config.validate().expect_err("broken PEM");
    assert!(!format!("{error}").contains("s3cret-token"));
}
