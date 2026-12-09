//! Sidecar session lifecycle and request/response.
//!
//! A [`Sidecar`] composes two halves. A [`Session`] holds the protocol dispatch
//! state, and a [`TransportRuntime`] owns the transport's split halves, reader
//! and writer threads, and the per-request abort action. The runtime shares the
//! session with both threads.
//!
//! The environment clones this handle so the registry lock is never held across
//! a round trip (ADR 0002 decision 3).

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use flex_odbc_proto::{CancelRequest, Request, request, response};

use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::ipc::{SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport};
use crate::odbc::auth::AuthCapabilities;
use crate::session::{self, InFlight, Session, lock};

pub use crate::session::{CancelOutcome, CancelTarget};

pub struct Sidecar {
    /// Pending waiters, round-trip slots, and in-flight record, shared with the
    /// reader and writer threads.
    session: Arc<Session>,
    /// The transport halves and their threads.
    transport: TransportRuntime,
    /// Auth capability bits from the handshake (ADR 0009 decision 4).
    supports_auth_material: std::sync::atomic::AtomicBool,
    supports_auth_config: std::sync::atomic::AtomicBool,
    /// Whether the sidecar advertised a static-snapshot cursor (ADR 0010
    /// decision 3).
    supports_static_cursor: std::sync::atomic::AtomicBool,
}

impl Sidecar {
    /// Connect to the gRPC sidecar the plan names for an environment.
    pub fn connect_grpc(plan: &crate::transport::GrpcClientPlan) -> Result<Self, SidecarError> {
        let session = Arc::new(Session::new());
        let transport = TransportRuntime::connect(plan, Arc::clone(&session))?;
        Ok(Self::from_parts(session, transport))
    }

    /// A plaintext channel for the transport tests. Production constructors
    /// never accept plaintext.
    #[cfg(test)]
    pub(crate) fn connect_grpc_plaintext(endpoint: &str) -> Result<Self, SidecarError> {
        let session = Arc::new(Session::new());
        let transport = TransportRuntime::connect_plaintext(endpoint, Arc::clone(&session))?;
        Ok(Self::from_parts(session, transport))
    }

    fn from_parts(session: Arc<Session>, transport: TransportRuntime) -> Self {
        Self {
            session,
            transport,
            supports_auth_material: std::sync::atomic::AtomicBool::new(false),
            supports_auth_config: std::sync::atomic::AtomicBool::new(false),
            supports_static_cursor: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Whether the session was marked dead, for the transport tests.
    #[cfg(test)]
    pub(crate) fn session_is_dead(&self) -> bool {
        self.session.is_dead()
    }

    /// Record the capability the handshake reply advertised.
    pub fn set_supports_cancel(&self, supported: bool) {
        self.session.set_supports_cancel(supported);
    }

    /// Record whether the handshake reply advertised a static cursor.
    pub fn set_supports_static_cursor(&self, supported: bool) {
        self.supports_static_cursor
            .store(supported, std::sync::atomic::Ordering::Release);
    }

    /// Whether the handshake reply advertised a static cursor.
    pub fn supports_static_cursor(&self) -> bool {
        self.supports_static_cursor
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Record the auth capability bits the handshake reply advertised.
    pub fn set_auth_capabilities(&self, capabilities: AuthCapabilities) {
        self.supports_auth_material.store(
            capabilities.supports_auth_material,
            std::sync::atomic::Ordering::Release,
        );
        self.supports_auth_config.store(
            capabilities.supports_auth_config,
            std::sync::atomic::Ordering::Release,
        );
    }

    /// The auth capability bits the handshake reply advertised.
    pub fn auth_capabilities(&self) -> AuthCapabilities {
        AuthCapabilities {
            supports_auth_material: self
                .supports_auth_material
                .load(std::sync::atomic::Ordering::Acquire),
            supports_auth_config: self
                .supports_auth_config
                .load(std::sync::atomic::Ordering::Acquire),
        }
    }

    /// Send one versioned request and decode the enveloped response.
    ///
    /// `deadline` is the ODBC attribute's deadline for this operation; `None`
    /// waits without a deadline.
    pub fn request(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        // Hold the round-trip slot, never the environment's sidecar lock.
        let _slot = self.session.request_slot();

        if self.session.is_dead() {
            return Err(IpcError::Closed);
        }

        let in_flight = InFlight::from_body(request_id, &body, deadline);
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        let receiver = self.session.register(request_id);

        // Re-check after registering so a reader that exited concurrently
        // wakes this waiter instead of leaving it to run out its deadline.
        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return Err(IpcError::Closed);
        }

        // Publish the in-flight record and enqueue the request under the same
        // short lock. Enqueueing is non-blocking, so the caller is never stuck
        // in a write; a concurrent cancel goes through the same channel, so
        // its request cannot be written before the request it targets.
        let sent = self
            .transport
            .write_after(request, || self.session.publish_in_flight(in_flight))
            .is_ok();
        if !sent {
            self.session.remove_waiter(request_id);
            self.session.clear_in_flight_if(request_id);
            return Err(IpcError::Closed);
        }

        let response = match self.session.wait(&receiver, deadline) {
            Ok(response) => response,
            Err(error) => {
                self.session.remove_waiter(request_id);
                self.session.clear_in_flight_if(request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline abandons only this request; the
                    // transport cancels the in-flight RPC and keeps the session.
                    self.transport.abort_request();
                }
                // A fatal authentication rejection wakes the waiter through
                // the closed-session path; report the specific cause so the
                // entrypoints can post `08S01` rather than a generic failure.
                if self.session.auth_failed() && matches!(error, IpcError::Closed) {
                    return Err(IpcError::Unauthenticated);
                }
                return Err(error);
            }
        };
        self.session.clear_in_flight_if(request_id);

        if response.protocol_version != PROTOCOL_VERSION {
            return Err(IpcError::Protocol(format!(
                "sidecar replied with protocol version {} (expected {PROTOCOL_VERSION})",
                response.protocol_version
            )));
        }
        if response.request_id != request_id {
            return Err(IpcError::Protocol(format!(
                "sidecar echoed request id {} (expected {request_id})",
                response.request_id
            )));
        }
        response
            .body
            .ok_or_else(|| IpcError::Protocol("response carried no body".to_owned()))
    }

    /// Cancel the in-flight request `target` names, without taking the
    /// round-trip slot (ADR 0002 decision 4).
    ///
    /// The request goes out only when the sidecar advertised support and the
    /// target matches the in-flight record.
    pub fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        match self.session.plan_cancel(target) {
            session::CancelPlan::NoOperation => CancelOutcome::NoOperation,
            session::CancelPlan::Unsupported => CancelOutcome::Unsupported,
            session::CancelPlan::Send {
                target_request_id,
                deadline,
            } => {
                // At most one cancel control request may be outstanding. A
                // concurrent cancel is advisory: report success without a
                // frame rather than blocking or queueing (ADR 0002).
                let Some(_cancel_slot) = self.session.try_cancel_slot() else {
                    return CancelOutcome::NoOperation;
                };
                self.send_cancel(request_id, target_request_id, deadline)
            }
        }
    }

    /// Write one `CancelRequest` and wait for its acknowledgement under the
    /// deadline of the operation it targets.
    fn send_cancel(
        &self,
        request_id: u64,
        target_request_id: u64,
        deadline: Option<Duration>,
    ) -> CancelOutcome {
        if self.session.is_dead() {
            return CancelOutcome::Transport;
        }

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(request::Body::Cancel(CancelRequest { target_request_id })),
        };
        let receiver = self.session.register(request_id);

        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }
        if self.transport.write(request).is_err() {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }

        let result = self.session.wait(&receiver, deadline);
        if result.is_err() {
            self.session.remove_waiter(request_id);
            if matches!(result, Err(IpcError::Timeout { .. } | IpcError::Closed)) {
                // A missed acknowledgement abandons only this control request.
                self.transport.abort_request();
            }
        }
        session::cancel_outcome(result, request_id, target_request_id)
    }

    /// Terminate the transport, stop the reader and writer threads, and close
    /// the session. The caller sends `free_env` first.
    ///
    /// Idempotent and error-swallowing, so it is safe from `Drop` and from any
    /// thread that holds a cloned handle.
    pub fn shutdown(&self) {
        self.terminate();
    }

    /// Run the per-request abort action, for the reader-loop fate test.
    #[cfg(test)]
    fn abort_request(&self) {
        self.transport.abort_request();
    }

    fn terminate(&self) {
        self.transport.terminate(&self.session);
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// The transport half of a sidecar connection: the split send and receive
/// halves, the abort action, and the reader and writer threads.
///
/// One reader thread owns the receive half and dispatches each response to its
/// waiter by `request_id`; a writer thread owns the send half and writes queued
/// requests in order, so a caller never blocks in a message write without a
/// deadline.
struct TransportRuntime {
    /// The transport's abort and close action.
    abort: Box<dyn SessionAbort>,
    /// Requests queued for the writer thread. Only this thread touches the
    /// transport, so messages stay atomic and FIFO.
    writer: Mutex<Option<Sender<Request>>>,
    reader: Mutex<Option<JoinHandle<()>>>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
}

impl TransportRuntime {
    /// Connect to the gRPC sidecar the plan names and supervise its channel
    /// session.
    fn connect(
        plan: &crate::transport::GrpcClientPlan,
        session: Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect(plan)?;
        Self::start(Box::new(transport), session)
    }

    /// A plaintext channel for the transport tests.
    #[cfg(test)]
    fn connect_plaintext(endpoint: &str, session: Arc<Session>) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect_plaintext(endpoint)
            .map_err(SidecarError::Connect)?;
        Self::start(Box::new(transport), session)
    }

    /// Split the transport seam and start the writer and reader threads.
    fn start(
        transport: Box<dyn SessionTransport>,
        session: Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let SessionParts {
            sender: session_sender,
            receiver: session_receiver,
            abort,
        } = transport.into_split();

        // The writer thread is the only writer, so messages stay atomic and
        // FIFO. Enqueueing is non-blocking even when the peer has stopped
        // reading.
        let (request_sender, request_receiver) = mpsc::channel::<Request>();
        let writer_session = Arc::clone(&session);
        let writer_thread = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-writer".to_owned())
            .spawn(move || write_loop(session_sender, request_receiver, writer_session))
        {
            Ok(handle) => handle,
            Err(error) => {
                abort.close();
                return Err(SidecarError::Thread(error));
            }
        };

        let reader_session = Arc::clone(&session);
        let reader_handle = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-reader".to_owned())
            .spawn(move || read_loop(session_receiver, reader_session))
        {
            Ok(handle) => handle,
            Err(error) => {
                // The transport is already open; dropping the sender ends the
                // writer thread and closing unblocks it.
                drop(request_sender);
                abort.close();
                let _ = writer_thread.join();
                return Err(SidecarError::Thread(error));
            }
        };

        Ok(Self {
            abort,
            writer: Mutex::new(Some(request_sender)),
            reader: Mutex::new(Some(reader_handle)),
            writer_thread: Mutex::new(Some(writer_thread)),
        })
    }

    /// Enqueue one request for the writer thread.
    ///
    /// The short writer mutex serializes enqueueing with the request path, so
    /// a cancel request cannot overtake the data request it targets. Enqueueing
    /// is non-blocking and the writer thread keeps messages whole.
    fn write(&self, request: Request) -> Result<(), IpcError> {
        self.write_after(request, || {})
    }

    /// Enqueue one request, running `publish` under the same short writer lock.
    ///
    /// This keeps the in-flight record visible before the writer can take the
    /// request, so a concurrent cancel cannot be written before the request it
    /// targets. `publish` runs only when a writer is still attached.
    fn write_after(&self, request: Request, publish: impl FnOnce()) -> Result<(), IpcError> {
        let sender = lock(&self.writer);
        let sender = sender.as_ref().ok_or(IpcError::Closed)?;
        publish();
        sender.send(request).map_err(|_| IpcError::Closed)
    }

    /// Stop queueing requests by dropping the writer channel's sender.
    fn close_writer(&self) {
        let _ = lock(&self.writer).take();
    }

    /// The per-request action for a missed request or cancel acknowledgement:
    /// cancel the in-flight RPC, leaving the session usable.
    fn abort_request(&self) {
        self.abort.abort();
    }

    /// Terminate the transport and join the threads.
    ///
    /// Closing cancels in-flight calls and wakes the reader with `Closed` so it
    /// exits. Idempotent.
    fn terminate(&self, session: &Session) {
        session.mark_dead();
        // Stop queueing first. The sender sits behind a short mutex and the
        // channel is unbounded, so this cannot wait behind a writer that is
        // blocked.
        self.close_writer();
        self.abort.close();
        session.wake_waiters();
        session.clear_in_flight();
        self.join();
    }

    /// Join the writer thread, then the reader thread.
    ///
    /// The caller closes the transport first so both threads are unblocked.
    fn join(&self) {
        if let Some(handle) = lock(&self.writer_thread).take() {
            let _ = handle.join();
        }
        if let Some(handle) = lock(&self.reader).take() {
            let _ = handle.join();
        }
    }

    /// A runtime with finished thread handles and a live writer channel, so
    /// policy can be tested without a transport.
    #[cfg(test)]
    fn from_parts(abort: Box<dyn SessionAbort>, writer: Sender<Request>) -> Self {
        Self {
            abort,
            writer: Mutex::new(Some(writer)),
            reader: Mutex::new(Some(std::thread::spawn(|| {}))),
            writer_thread: Mutex::new(Some(std::thread::spawn(|| {}))),
        }
    }
}

/// Write queued requests to the session, in order.
///
/// This is the only writer, so messages stay whole and FIFO. A write error
/// means the connection is gone: mark the transport dead and wake every waiter,
/// exactly as the reader loop does. The loop also ends when `close_writer`
/// drops the sender.
fn write_loop(
    mut sender: Box<dyn SessionSender>,
    receiver: Receiver<Request>,
    session: Arc<Session>,
) {
    while let Ok(request) = receiver.recv() {
        if sender.send(&request).is_err() {
            break;
        }
    }

    session.transport_stopped();
}

/// Receive responses and hand each to the waiter registered for its id.
///
/// The in-flight record is cleared as soon as its response is dispatched, so a
/// cancel cannot target a request the reader already finished.
///
/// `IpcError::Aborted` is a per-request event: the request's own waiter has
/// already stopped waiting, so the reader discards it and keeps receiving,
/// which is how a timeout leaves the session usable. A server-reported
/// per-request failure is routed to the request occupying the round-trip slot
/// and also keeps the session usable. Every other receive error or a clean EOF
/// stops the loop and marks the transport dead, so waiters fail promptly; a
/// decode failure surfaces as `IpcError::Decode` from `recv`.
fn read_loop(mut receiver: Box<dyn SessionReceiver>, session: Arc<Session>) {
    loop {
        match receiver.recv() {
            Ok(response) => session.dispatch(response),
            Err(IpcError::Aborted) => continue,
            Err(error) if error.is_server_failure() => session.dispatch_failure(error),
            Err(error) => {
                if error.is_auth_failure() {
                    session.mark_auth_failure();
                }
                break;
            }
        }
    }

    session.transport_stopped();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use flex_odbc_proto::{AllocEnvRequest, ConnectRequest, Response};

    /// Records how often the seam's abort action ran.
    struct RecordingAbort(Arc<AtomicUsize>);

    impl SessionAbort for RecordingAbort {
        fn abort(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A `Sidecar` with finished thread handles, a live writer channel, and a
    /// recording abort, so policy can be tested without a transport.
    fn test_sidecar(aborts: Arc<AtomicUsize>) -> (Sidecar, Receiver<Request>) {
        let (writer, requests) = mpsc::channel::<Request>();
        let sidecar = Sidecar {
            session: Arc::new(Session::new()),
            transport: TransportRuntime::from_parts(Box::new(RecordingAbort(aborts)), writer),
            supports_auth_material: std::sync::atomic::AtomicBool::new(false),
            supports_auth_config: std::sync::atomic::AtomicBool::new(false),
            supports_static_cursor: std::sync::atomic::AtomicBool::new(false),
        };
        (sidecar, requests)
    }

    fn ok_operation(request_id: u64) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success: true,
                    ..Default::default()
                },
            )),
        }
    }

    #[test]
    fn a_request_with_no_deadline_waits_for_a_late_response() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));

        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let request = requests.recv().expect("the request reaches the writer");
                // Longer than the small deadline the other tests use, so a
                // substituted private default would have failed this request.
                std::thread::sleep(Duration::from_millis(100));
                session.dispatch(ok_operation(request.request_id));
            });

            sidecar
                .request(1, request::Body::AllocEnv(AllocEnvRequest {}), None)
                .expect("no deadline waits for the reply")
        });

        assert!(matches!(body, response::Body::Operation(_)));
        assert_eq!(aborts.load(Ordering::SeqCst), 0, "nothing aborted");
        assert!(!sidecar.session.is_dead());
    }

    #[test]
    fn a_request_deadline_aborts_the_request_and_keeps_the_session_alive() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) = test_sidecar(Arc::clone(&aborts));

        let body = request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id: 7,
            auth: None,
        });
        let error = match sidecar.request(1, body, Some(Duration::from_millis(20))) {
            Ok(_) => panic!("an unanswered request must time out"),
            Err(error) => error,
        };

        assert!(matches!(error, IpcError::Timeout { .. }));
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the deadline aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed deadline must not kill the session"
        );
        assert!(sidecar.session.pending_is_empty());
        assert!(sidecar.session.in_flight_is_none());
    }

    #[test]
    fn a_cancel_ack_deadline_aborts_through_the_seam() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) = test_sidecar(Arc::clone(&aborts));
        sidecar.set_supports_cancel(true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 1,
            connection_id: Some(7),
            statement_id: None,
            deadline: Some(Duration::from_millis(20)),
        });

        let outcome = sidecar.cancel(2, CancelTarget::Connection(7));

        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(outcome.sql_state(), Some("08001"));
        assert!(sidecar.session.pending_is_empty());
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the missed acknowledgement aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed acknowledgement must not kill the session"
        );
    }

    #[test]
    fn a_statement_cancel_sends_the_in_flight_request_id() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        sidecar.set_supports_cancel(true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 41,
            connection_id: Some(7),
            statement_id: Some(9),
            deadline: Some(Duration::from_millis(20)),
        });

        let outcome = sidecar.cancel(
            2,
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        );

        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(outcome.sql_state(), Some("08001"));
        let sent = requests
            .recv()
            .expect("the cancel frame reaches the writer");
        match sent.body {
            Some(request::Body::Cancel(cancel)) => {
                assert_eq!(cancel.target_request_id, 41);
            }
            other => panic!("expected a cancel frame, got {other:?}"),
        }
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the missed acknowledgement aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed statement acknowledgement must not kill the session"
        );
    }

    #[test]
    fn a_concurrent_statement_cancel_is_advisory_and_writes_no_frame() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        sidecar.set_supports_cancel(true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 41,
            connection_id: Some(7),
            statement_id: Some(9),
            deadline: Some(Duration::from_millis(20)),
        });

        let _slot = sidecar
            .session
            .try_cancel_slot()
            .expect("the first cancel takes the slot");
        let outcome = sidecar.cancel(
            2,
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        );

        assert_eq!(outcome, CancelOutcome::NoOperation);
        assert!(
            requests.try_recv().is_err(),
            "a concurrent cancel writes no frame"
        );
        assert_eq!(aborts.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod grpc_tests {
    use super::*;

    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::Instant;

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{ConnectRequest, OperationResponse, Response};

    use crate::ipc::grpc::test_support::{TestServer, WAIT};

    fn connect_body(connection_id: u64) -> request::Body {
        request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id,
            auth: None,
        })
    }

    fn ok_operation(request_id: u64) -> TonicResponse<Response> {
        TonicResponse::new(Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Operation(OperationResponse {
                success: true,
                ..Default::default()
            })),
        })
    }

    fn assert_operation(body: response::Body) {
        match body {
            response::Body::Operation(operation) => assert!(operation.success),
            other => panic!("expected an operation response, got {other:?}"),
        }
    }

    /// Answer every request with a successful operation except request id 1,
    /// which blocks and records when its future is dropped.
    struct FirstRequestBlocks {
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
    impl SidecarService for FirstRequestBlocks {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            if request.request_id == 1 {
                let _flag = DropFlag(Arc::clone(&self.dropped));
                let _ = self.started.send(());
                std::future::pending::<()>().await;
                unreachable!("the pending future never resolves")
            }
            Ok(ok_operation(request.request_id))
        }
    }

    #[test]
    fn grpc_request_deadline_cancels_the_rpc_and_keeps_the_session_alive() {
        let (started, started_rx) = mpsc::channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let server = TestServer::start(FirstRequestBlocks {
            started,
            dropped: Arc::clone(&dropped),
        });
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");

        let error = sidecar
            .request(1, connect_body(7), Some(Duration::from_millis(300)))
            .expect_err("the unanswered request must time out");
        assert!(matches!(error, IpcError::Timeout { .. }), "got {error:?}");
        started_rx
            .recv_timeout(WAIT)
            .expect("the handler did not start");
        assert!(
            !sidecar.session.is_dead(),
            "a per-request timeout must not kill the session"
        );

        let deadline = Instant::now() + WAIT;
        while !dropped.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dropped.load(Ordering::Acquire),
            "the timed-out RPC must be cancelled"
        );

        let body = sidecar
            .request(2, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
    }

    /// Answer every request with a successful operation.
    struct AlwaysOk;

    #[async_trait]
    impl SidecarService for AlwaysOk {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(ok_operation(request.request_id))
        }
    }

    #[test]
    fn grpc_abort_during_recv_does_not_end_the_session() {
        let server = TestServer::start(AlwaysOk);
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");

        // The reader is blocked in `recv` with no request in flight.
        sidecar.abort_request();
        assert!(
            !sidecar.session.is_dead(),
            "a per-request abort must not kill the session"
        );

        let body = sidecar
            .request(1, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
        assert!(!sidecar.session.is_dead());
    }

    /// Block the in-flight data request and never acknowledge a cancel.
    struct CancelNeverAcked {
        started: mpsc::Sender<()>,
    }

    #[async_trait]
    impl SidecarService for CancelNeverAcked {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            match request.body {
                Some(request::Body::Cancel(_)) => std::future::pending::<()>().await,
                _ if request_id == 1 => {
                    let _ = self.started.send(());
                    std::future::pending::<()>().await;
                }
                _ => return Ok(ok_operation(request_id)),
            }
            unreachable!("the pending future never resolves")
        }
    }

    #[test]
    fn grpc_cancel_ack_timeout_keeps_the_session_alive() {
        let (started, started_rx) = mpsc::channel();
        let server = TestServer::start(CancelNeverAcked { started });
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");
        sidecar.set_supports_cancel(true);

        let data_error = std::thread::scope(|scope| {
            let handle = scope
                .spawn(|| sidecar.request(1, connect_body(7), Some(Duration::from_millis(300))));
            started_rx
                .recv_timeout(WAIT)
                .expect("the data handler did not start");
            let outcome = sidecar.cancel(100, CancelTarget::Connection(7));
            assert_eq!(outcome, CancelOutcome::Transport);
            handle.join().expect("data request thread")
        });
        assert!(
            matches!(data_error, Err(IpcError::Timeout { .. })),
            "got {data_error:?}"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a cancel acknowledgement timeout must not kill the session"
        );

        let body = sidecar
            .request(2, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
    }

    #[test]
    fn grpc_connect_failure_is_a_sidecar_error() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let address = listener.local_addr().expect("reserved address");
        drop(listener);
        let endpoint = format!("http://{address}");

        let result = std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                let _ = tx.send(Sidecar::connect_grpc_plaintext(&endpoint));
            });
            rx.recv_timeout(WAIT)
                .expect("connect did not return within the bound")
        });

        assert!(
            matches!(result, Err(SidecarError::Connect(_))),
            "got {:?}",
            result.map(|_| "connected")
        );
    }
}
