//! Blocking gRPC session transport over the unary `Sidecar.Call` RPC.
//!
//! The transport carries the same [`Request`] / [`Response`] envelope as the
//! pipe (ADR 0007 section 2): HTTP/2 frames the messages, so there is no 4-byte
//! length prefix and no opaque `bytes` wrapper. One operation is one unary
//! call, and a caller's `send` enqueues the request without waiting while
//! `recv` blocks on a `std::sync::mpsc` queue fed by the call tasks.
//!
//! A multi-thread tokio runtime owned by the transport drives the channel. The
//! split halves and abort action share that owning state, but no spawned task
//! does, so dropping the last half on an OS thread tears the runtime down
//! outside async context.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Channel, Endpoint};
use flex_odbc_proto::tonic::{Code, Status};
use flex_odbc_proto::{Request, Response};
use prost::Message;
use tokio::runtime::Runtime;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_util::sync::CancellationToken;

use crate::error::IpcError;
use crate::ipc::{
    PROTOCOL_VERSION, SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport,
};

/// The maximum encoded message size accepted in either direction: 64 MiB.
///
/// This is the same bound the pipe codec enforces. It is applied to the
/// generated client's and server's encode/decode limits and checked on
/// [`SessionSender::send`] before a request is queued or encoded.
pub const MAX_MESSAGE_SIZE: usize = 64 * 1024 * 1024;

/// Bound on one connection attempt, including a reconnect after the channel
/// drops.
///
/// The OS can take seconds to report a refused connection, so this keeps an
/// unreachable endpoint from blocking construction and a broken channel from
/// hanging a call. It is a transport-internal bound, not the session deadline.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);

/// A blocking [`SessionTransport`] over a gRPC channel.
pub struct GrpcTransport {
    state: Arc<TransportState>,
}

impl GrpcTransport {
    /// Connect eagerly to `endpoint`, failing with [`IpcError::Closed`] when the
    /// endpoint is unreachable.
    pub fn connect(endpoint: &str) -> Result<Self, IpcError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("flex-odbc-grpc")
            .build()
            .map_err(|_| IpcError::Closed)?;

        let endpoint = Endpoint::from_shared(endpoint.to_owned())
            .map_err(|error| IpcError::Protocol(format!("invalid gRPC endpoint: {error}")))?
            .connect_timeout(CONNECT_TIMEOUT);
        let channel = runtime
            .block_on(endpoint.connect())
            .map_err(|_| IpcError::Closed)?;

        let client = SidecarClient::new(channel)
            .max_encoding_message_size(MAX_MESSAGE_SIZE)
            .max_decoding_message_size(MAX_MESSAGE_SIZE);

        let (request_tx, request_rx) = tokio_mpsc::unbounded_channel();
        let (results_tx, results_rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            dead: AtomicBool::new(false),
            abort_sent: AtomicBool::new(false),
            close_sent: AtomicBool::new(false),
            in_flight: Mutex::new(HashMap::new()),
            results_tx,
        });

        runtime.spawn(dispatch_loop(request_rx, client, Arc::clone(&shared)));

        Ok(Self {
            state: Arc::new(TransportState {
                request_tx,
                results_rx: Mutex::new(results_rx),
                shared,
                _runtime: runtime,
            }),
        })
    }
}

impl SessionTransport for GrpcTransport {
    fn into_split(self: Box<Self>) -> SessionParts {
        let state = self.state;
        SessionParts {
            sender: Box::new(GrpcSender {
                state: Arc::clone(&state),
            }),
            receiver: Box::new(GrpcReceiver {
                state: Arc::clone(&state),
            }),
            abort: Box::new(GrpcAbort { state }),
        }
    }
}

/// State owned by the split halves and the abort action.
///
/// The runtime is held here so the last of those parts drops it on an OS
/// thread. It is declared last so the request channel closes before the
/// runtime shuts down.
struct TransportState {
    request_tx: tokio_mpsc::UnboundedSender<Request>,
    results_rx: Mutex<Receiver<Result<Response, IpcError>>>,
    shared: Arc<Shared>,
    _runtime: Runtime,
}

/// State shared with the dispatch and per-call tasks.
///
/// A spawned task holds this `Arc`, never the owning [`TransportState`].
struct Shared {
    dead: AtomicBool,
    abort_sent: AtomicBool,
    close_sent: AtomicBool,
    in_flight: Mutex<HashMap<u64, CancellationToken>>,
    results_tx: Sender<Result<Response, IpcError>>,
}

impl Shared {
    /// Queue one result and mark the transport dead when it is unrecoverable.
    fn record(&self, result: Result<Response, IpcError>) {
        if let Err(error) = &result {
            if is_fatal(error) {
                self.dead.store(true, Ordering::Release);
            }
        }
        let _ = self.results_tx.send(result);
    }
}

/// The send half of a gRPC transport.
struct GrpcSender {
    state: Arc<TransportState>,
}

impl SessionSender for GrpcSender {
    fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        let shared = &self.state.shared;
        if shared.dead.load(Ordering::Acquire) {
            return Err(IpcError::Closed);
        }

        let encoded_len = request.encoded_len();
        if encoded_len > MAX_MESSAGE_SIZE {
            return Err(IpcError::Protocol(format!(
                "request of {encoded_len} bytes exceeds the {MAX_MESSAGE_SIZE}-byte gRPC message bound"
            )));
        }

        // A new request starts a fresh abort epoch: repeated aborts without a
        // send stay idempotent, while a per-request abort leaves the transport
        // usable for the next operation (ADR 0007 section 3).
        shared.abort_sent.store(false, Ordering::Release);

        if self.state.request_tx.send(request.clone()).is_err() {
            shared.dead.store(true, Ordering::Release);
            let _ = shared.results_tx.send(Err(IpcError::Closed));
            return Err(IpcError::Closed);
        }
        Ok(())
    }
}

/// The receive half of a gRPC transport.
struct GrpcReceiver {
    state: Arc<TransportState>,
}

impl SessionReceiver for GrpcReceiver {
    fn recv(&mut self) -> Result<Response, IpcError> {
        let shared = &self.state.shared;
        let results = lock(&self.state.results_rx);

        if shared.dead.load(Ordering::Acquire) {
            return match results.try_recv() {
                Ok(result) => result,
                Err(_) => Err(IpcError::Closed),
            };
        }

        match results.recv() {
            Ok(result) => {
                if let Err(IpcError::Closed | IpcError::Protocol(_)) = &result {
                    shared.dead.store(true, Ordering::Release);
                }
                result
            }
            Err(_) => {
                shared.dead.store(true, Ordering::Release);
                Err(IpcError::Closed)
            }
        }
    }
}

/// The abort action: cancel every in-flight call and unblock `recv`.
struct GrpcAbort {
    state: Arc<TransportState>,
}

impl SessionAbort for GrpcAbort {
    fn abort(&self) {
        let shared = &self.state.shared;
        // Idempotent: exactly one sentinel is enqueued for the session, no
        // matter how many times the supervisor or a deadline calls abort.
        if shared.abort_sent.swap(true, Ordering::AcqRel) {
            return;
        }

        cancel_in_flight(shared);
        let _ = shared.results_tx.send(Err(IpcError::Aborted));
    }

    fn close(&self) {
        let shared = &self.state.shared;
        // The terminal close happens once: a second call finds the flag set
        // and queues no second sentinel.
        if shared.close_sent.swap(true, Ordering::AcqRel) {
            return;
        }

        // Fail fast from now on and wake the reader with a terminal error.
        // `abort_sent` keeps a later per-request abort from queueing again.
        shared.dead.store(true, Ordering::Release);
        shared.abort_sent.store(true, Ordering::Release);
        cancel_in_flight(shared);
        let _ = shared.results_tx.send(Err(IpcError::Closed));
    }
}

/// Cancel every call still registered in flight.
fn cancel_in_flight(shared: &Shared) {
    let tokens: Vec<CancellationToken> = lock(&shared.in_flight).values().cloned().collect();
    for token in tokens {
        token.cancel();
    }
}

/// Receive requests and spawn exactly one unary call task per request.
async fn dispatch_loop(
    mut requests: tokio_mpsc::UnboundedReceiver<Request>,
    client: SidecarClient<Channel>,
    shared: Arc<Shared>,
) {
    while let Some(request) = requests.recv().await {
        tokio::spawn(run_call(client.clone(), request, Arc::clone(&shared)));
    }
}

/// Run one unary call, register its cancellation token, and queue the result.
///
/// The result is keyed by `request_id` that the task read from the request;
/// responses may reach `recv` in any order and the session routes by id.
async fn run_call(mut client: SidecarClient<Channel>, request: Request, shared: Arc<Shared>) {
    let request_id = request.request_id;
    let token = CancellationToken::new();
    lock(&shared.in_flight).insert(request_id, token.clone());

    // Abort may have run between `send` and this registration; its one sentinel
    // is already queued and this call must not queue a second one.
    if shared.abort_sent.load(Ordering::Acquire) {
        token.cancel();
    }

    let outcome = tokio::select! {
        biased;
        _ = token.cancelled() => None,
        result = client.call(request) => Some(result),
    };

    lock(&shared.in_flight).remove(&request_id);

    match outcome {
        // Abort already queued the sentinel; the cancellation branch queues none.
        None => {}
        Some(Ok(response)) => {
            let response = response.into_inner();
            if response.protocol_version != PROTOCOL_VERSION {
                shared.record(Err(IpcError::Protocol(format!(
                    "response for request {request_id} carried protocol version {}, expected {PROTOCOL_VERSION}",
                    response.protocol_version
                ))));
            } else {
                shared.record(Ok(response));
            }
        }
        Some(Err(status)) => shared.record(Err(map_status(status))),
    }
}

/// Map a gRPC status onto the host's transport errors.
///
/// `Cancelled` is a per-request abort, `Unavailable` means the channel is gone,
/// and every other status (including tonic's own decode and size failures) is a
/// protocol error carrying the code and message.
fn map_status(status: Status) -> IpcError {
    match status.code() {
        Code::Cancelled => IpcError::Aborted,
        Code::Unavailable => IpcError::Closed,
        code => IpcError::Protocol(format!("gRPC {:?}: {}", code, status.message())),
    }
}

/// A `Closed` or `Protocol` result is unrecoverable for the transport.
fn is_fatal(error: &IpcError) -> bool {
    matches!(error, IpcError::Closed | IpcError::Protocol(_))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An in-process loopback tonic server shared by the transport, sidecar, and
/// environment tests.
#[cfg(all(test, feature = "grpc"))]
pub(crate) mod test_support {
    use std::sync::mpsc;
    use std::time::Duration;

    use flex_odbc_proto::grpc::sidecar_server::{Sidecar, SidecarServer};
    use flex_odbc_proto::tonic::transport::Server;
    use tokio::net::TcpListener as TokioTcpListener;
    use tokio_stream::wrappers::TcpListenerStream;

    use super::MAX_MESSAGE_SIZE;

    /// Bound on every test wait, so a regression fails instead of hanging.
    pub(crate) const WAIT: Duration = Duration::from_secs(2);

    /// A tonic server on its own runtime, listening on loopback.
    pub(crate) struct TestServer {
        endpoint: String,
        shutdown: Option<tokio::sync::oneshot::Sender<()>>,
        runtime: Option<tokio::runtime::Runtime>,
    }

    impl TestServer {
        pub(crate) fn start<S: Sidecar>(service: S) -> Self {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("server runtime");
            let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
            let (address_tx, address_rx) = mpsc::channel();

            runtime.spawn(async move {
                let listener = TokioTcpListener::bind("127.0.0.1:0")
                    .await
                    .expect("bind loopback listener");
                let address = listener.local_addr().expect("listener address");
                address_tx
                    .send(format!("http://{address}"))
                    .expect("report listener address");

                let service = SidecarServer::new(service)
                    .max_decoding_message_size(MAX_MESSAGE_SIZE)
                    .max_encoding_message_size(MAX_MESSAGE_SIZE);
                let incoming = TcpListenerStream::new(listener);
                Server::builder()
                    .add_service(service)
                    .serve_with_incoming_shutdown(incoming, async {
                        let _ = shutdown_rx.await;
                    })
                    .await
                    .expect("serve gRPC");
            });

            let endpoint = address_rx
                .recv_timeout(WAIT)
                .expect("server did not report an address");
            Self {
                endpoint,
                shutdown: Some(shutdown_tx),
                runtime: Some(runtime),
            }
        }

        pub(crate) fn endpoint(&self) -> &str {
            &self.endpoint
        }

        /// Stop the listener and forcibly close its remaining connections.
        pub(crate) fn shutdown(mut self) {
            self.stop();
        }

        fn stop(&mut self) {
            if let Some(shutdown) = self.shutdown.take() {
                let _ = shutdown.send(());
            }
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown_timeout(WAIT);
            }
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(all(test, feature = "grpc"))]
mod tests {
    use super::*;

    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse};
    use flex_odbc_proto::{ConnectRequest, request};

    use super::test_support::{TestServer, WAIT};

    /// Echo the request id with protocol version 1.
    struct Echo;

    #[async_trait]
    impl Sidecar for Echo {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    /// Reply with an unsupported protocol version.
    struct WrongVersion;

    #[async_trait]
    impl Sidecar for WrongVersion {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION + 1,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    /// Signal when the handler starts, block forever, and record when the
    /// future is dropped.
    struct BlockingHandler {
        started: mpsc::Sender<()>,
        dropped: Arc<AtomicBool>,
    }

    struct DropFlag(Arc<AtomicBool>);

    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[async_trait]
    impl Sidecar for BlockingHandler {
        async fn call(
            &self,
            _request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let _flag = DropFlag(Arc::clone(&self.dropped));
            let _ = self.started.send(());
            std::future::pending::<()>().await;
            unreachable!("the pending future never resolves")
        }
    }

    /// Count calls without replying usefully.
    struct CountingHandler {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl Sidecar for CountingHandler {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    fn request(request_id: u64) -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: None,
        }
    }

    /// Run `recv` on a scoped thread and bound the wait.
    fn recv_bounded(
        receiver: &mut dyn SessionReceiver,
        wait: Duration,
    ) -> Result<Response, IpcError> {
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                let _ = tx.send(receiver.recv());
            });
            rx.recv_timeout(wait)
                .expect("recv did not return within the bound")
        })
    }

    fn connect(
        endpoint: &str,
    ) -> (
        Box<dyn SessionSender>,
        Box<dyn SessionReceiver>,
        Box<dyn SessionAbort>,
    ) {
        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect(endpoint).expect("transport should connect"));
        let SessionParts {
            sender,
            receiver,
            abort,
        } = transport.into_split();
        (sender, receiver, abort)
    }

    #[test]
    fn request_round_trips_through_the_unary_call() {
        let server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender.send(&request(7)).expect("send");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("recv");

        assert_eq!(response.request_id, 7);
        assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    }

    #[test]
    fn responses_route_by_request_id() {
        let server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender.send(&request(11)).expect("send first");
        sender.send(&request(22)).expect("send second");

        let mut ids = vec![
            recv_bounded(receiver.as_mut(), WAIT)
                .expect("recv first")
                .request_id,
            recv_bounded(receiver.as_mut(), WAIT)
                .expect("recv second")
                .request_id,
        ];
        ids.sort_unstable();
        assert_eq!(ids, vec![11, 22]);
    }

    #[test]
    fn abort_cancels_the_in_flight_call_and_unblocks_recv() {
        let (started_tx, started_rx) = mpsc::channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let server = TestServer::start(BlockingHandler {
            started: started_tx,
            dropped: Arc::clone(&dropped),
        });
        let (mut sender, mut receiver, abort) = connect(server.endpoint());

        sender.send(&request(5)).expect("send");
        started_rx
            .recv_timeout(WAIT)
            .expect("handler did not start");

        let abort_thread = std::thread::spawn(move || abort.abort());
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should abort");
        assert!(matches!(error, IpcError::Aborted), "got {error:?}");
        abort_thread.join().expect("abort thread");

        let deadline = Instant::now() + WAIT;
        while !dropped.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dropped.load(Ordering::Acquire),
            "the handler future should be dropped when the RPC is cancelled"
        );
    }

    #[test]
    fn abort_unblocks_recv_with_no_call_in_flight() {
        let server = TestServer::start(Echo);
        let (_sender, mut receiver, abort) = connect(server.endpoint());

        abort.abort();
        abort.abort();

        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should abort");
        assert!(matches!(error, IpcError::Aborted), "got {error:?}");
    }

    #[test]
    fn oversize_request_is_rejected_before_send() {
        let calls = Arc::new(AtomicUsize::new(0));
        let server = TestServer::start(CountingHandler {
            calls: Arc::clone(&calls),
        });
        let (mut sender, _receiver, _abort) = connect(server.endpoint());

        let oversize = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 9,
            body: Some(request::Body::Connect(ConnectRequest {
                connection_string: "x".repeat(MAX_MESSAGE_SIZE + 1),
                connection_id: 0,
            })),
        };
        assert!(oversize.encoded_len() > MAX_MESSAGE_SIZE);

        let error = sender
            .send(&oversize)
            .expect_err("oversize send should fail");
        assert!(matches!(error, IpcError::Protocol(_)), "got {error:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the handler must not run");
    }

    #[test]
    fn wrong_protocol_version_is_a_protocol_error() {
        let server = TestServer::start(WrongVersion);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender.send(&request(3)).expect("send");
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should fail");
        assert!(matches!(error, IpcError::Protocol(_)), "got {error:?}");

        // A protocol error is unrecoverable: a later send fails fast.
        let error = sender.send(&request(4)).expect_err("send should fail fast");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
    }

    #[test]
    fn closed_endpoint_fails_fast() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let address = listener.local_addr().expect("reserved address");
        drop(listener);
        let endpoint = format!("http://{address}");

        let result = std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                let _ = tx.send(GrpcTransport::connect(&endpoint));
            });
            rx.recv_timeout(WAIT)
                .expect("connect did not return within the bound")
        });

        assert!(
            matches!(result, Err(IpcError::Closed)),
            "got {:?}",
            result.map(|_| "connected")
        );
    }

    #[test]
    fn dropped_channel_fails_fast() {
        let server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender.send(&request(1)).expect("send before shutdown");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("recv before shutdown");
        assert_eq!(response.request_id, 1);

        server.shutdown();

        sender.send(&request(2)).expect("enqueue after shutdown");
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv after shutdown");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");

        let started = Instant::now();
        let error = sender
            .send(&request(3))
            .expect_err("later send should fail");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
        assert!(
            started.elapsed() < WAIT,
            "a later send must return without blocking"
        );
    }

    #[test]
    fn status_mapping_is_explicit() {
        assert!(matches!(
            map_status(Status::cancelled("cancelled")),
            IpcError::Aborted
        ));
        assert!(matches!(
            map_status(Status::unavailable("unavailable")),
            IpcError::Closed
        ));

        match map_status(Status::invalid_argument("bad argument")) {
            IpcError::Protocol(message) => {
                assert!(message.contains("InvalidArgument"), "message: {message}");
                assert!(message.contains("bad argument"), "message: {message}");
            }
            other => panic!("expected a protocol error, got {other:?}"),
        }
    }
}
