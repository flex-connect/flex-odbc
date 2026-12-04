//! Sidecar process lifecycle and request/response.
//!
//! The sidecar is spawned with `std::process::Command`. Its stderr is kept
//! separate from stdout because stdout carries the framed protobuf stream:
//! anything a sidecar prints there would be read as a frame.
//!
//! One reader thread owns stdout and dispatches each response to its waiter by
//! `request_id`; writers serialize behind a mutex. The environment clones this
//! handle so the registry lock is never held across a round trip (ADR 0002
//! decision 3).

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use flex_odbc_proto::{CancelRequest, Request, Response, request, response};
use prost::Message;

use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::ipc::pipe::{PipeReader, PipeTransport, PipeWriter};
use crate::platform::CommandSpec;

/// Responses awaiting their waiter, keyed by the request id they answer.
type Pending = Arc<Mutex<HashMap<u64, Sender<Response>>>>;

/// The data request occupying the round-trip slot, readable by cancel without
/// taking that slot (ADR 0002 decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InFlight {
    request_id: u64,
    connection_id: Option<u64>,
    statement_id: Option<u64>,
}

impl InFlight {
    /// Record the target a request addresses, if any.
    fn from_body(request_id: u64, body: &request::Body) -> Self {
        let (connection_id, statement_id) = match body {
            request::Body::Connect(request) => (Some(request.connection_id), None),
            request::Body::Disconnect(request) => (Some(request.connection_id), None),
            request::Body::FreeConnect(request) => (Some(request.connection_id), None),
            request::Body::GetInfo(request) => (Some(request.connection_id), None),
            request::Body::Prepare(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Execute(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::ExecDirect(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Fetch(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::FreeStmt(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetTables(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetColumns(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::DescribeParam(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Hello(_)
            | request::Body::AllocEnv(_)
            | request::Body::FreeEnv(_)
            | request::Body::SetEnvAttr(_)
            | request::Body::AllocConnect(_)
            | request::Body::Cancel(_) => (None, None),
        };
        Self {
            request_id,
            connection_id,
            statement_id,
        }
    }

    /// Whether `target` names this request. A connection target matches any
    /// request on that connection; a statement target needs both ids.
    fn matches(self, target: CancelTarget) -> bool {
        match target {
            CancelTarget::Connection(connection_id) => self.connection_id == Some(connection_id),
            CancelTarget::Statement {
                connection_id,
                statement_id,
            } => {
                self.connection_id == Some(connection_id) && self.statement_id == Some(statement_id)
            }
        }
    }
}

/// The handle cancellation is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelTarget {
    /// `SQLCancelHandle(SQL_HANDLE_DBC, ...)`: the in-flight request for a
    /// connection.
    Connection(u64),
    /// `SQLCancel` / `SQLCancelHandle(SQL_HANDLE_STMT, ...)`: the in-flight
    /// request for a statement.
    Statement {
        connection_id: u64,
        statement_id: u64,
    },
}

/// The result of a cancel attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelOutcome {
    /// Nothing targets the handle; success without writing a frame.
    NoOperation,
    /// The sidecar acknowledged the cancel request.
    Accepted,
    /// An operation is in flight but the sidecar did not advertise support.
    Unsupported,
    /// The sidecar answered but did not report success.
    Rejected { sql_state: String, message: String },
    /// The pipe closed or the acknowledgement missed its deadline.
    Transport,
}

impl CancelOutcome {
    /// The SQLSTATE a failed cancel reports; `None` means success.
    pub fn sql_state(&self) -> Option<&str> {
        match self {
            Self::NoOperation | Self::Accepted => None,
            Self::Unsupported => Some("HYC00"),
            Self::Rejected { sql_state, .. } => Some(if sql_state.is_empty() {
                "HY000"
            } else {
                sql_state
            }),
            Self::Transport => Some("08001"),
        }
    }
}

/// What a cancel call does after reading the in-flight record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelPlan {
    /// Report success without writing a frame.
    NoOperation,
    /// An operation is in flight but the sidecar cannot cancel it.
    Unsupported,
    /// Write a `CancelRequest` for this request id.
    Send { target_request_id: u64 },
}

fn plan_cancel(
    in_flight: Option<InFlight>,
    target: CancelTarget,
    supports_cancel: bool,
) -> CancelPlan {
    let Some(record) = in_flight else {
        return CancelPlan::NoOperation;
    };
    if !record.matches(target) {
        return CancelPlan::NoOperation;
    }
    if !supports_cancel {
        return CancelPlan::Unsupported;
    }
    match target {
        // The statement form is an advisory no-op until sidecar workers can
        // interrupt a running operation (ADR 0002 decision 4, interim rule).
        CancelTarget::Statement { .. } => CancelPlan::NoOperation,
        CancelTarget::Connection(_) => CancelPlan::Send {
            target_request_id: record.request_id,
        },
    }
}

pub struct Sidecar {
    child: Mutex<Option<Child>>,
    writer: Mutex<Option<PipeWriter>>,
    pending: Pending,
    /// Set when the reader thread stops or the deadline fires.
    dead: Arc<AtomicBool>,
    /// One data request in flight per environment (ADR 0002 decision 1).
    slot: Mutex<()>,
    /// The request currently occupying `slot`, readable by cancel without the
    /// slot (ADR 0002 decision 3).
    in_flight: Mutex<Option<InFlight>>,
    /// Whether the sidecar advertised `HelloResponse.supports_cancel`.
    supports_cancel: AtomicBool,
    reader: Mutex<Option<JoinHandle<()>>>,
    /// Per-request deadline; `None` waits unbounded.
    timeout: Option<Duration>,
}

impl Sidecar {
    pub fn spawn(spec: &CommandSpec, timeout: Option<Duration>) -> Result<Self, SidecarError> {
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Never merge stderr into stdout: it shares the protocol pipe.
            .stderr(Stdio::inherit());

        let mut child = command.spawn().map_err(SidecarError::Spawn)?;
        // Both stdio streams are requested as pipes, so a missing one is
        // unexpected; reap the child rather than leaking an orphan.
        let Some(stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SidecarError::MissingStdio);
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SidecarError::MissingStdio);
        };

        let (writer, reader) = PipeTransport::new(stdin, stdout).into_split();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let dead = Arc::new(AtomicBool::new(false));

        let reader_pending = Arc::clone(&pending);
        let reader_dead = Arc::clone(&dead);
        let handle = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-reader".to_owned())
            .spawn(move || read_loop(reader, reader_pending, reader_dead))
        {
            Ok(handle) => handle,
            Err(error) => {
                // The child is already running; reap it rather than leaking an
                // orphan when the reader cannot start.
                let _ = child.kill();
                let _ = child.wait();
                return Err(SidecarError::Spawn(error));
            }
        };

        Ok(Self {
            child: Mutex::new(Some(child)),
            writer: Mutex::new(Some(writer)),
            pending,
            dead,
            slot: Mutex::new(()),
            in_flight: Mutex::new(None),
            supports_cancel: AtomicBool::new(false),
            reader: Mutex::new(Some(handle)),
            timeout,
        })
    }

    /// Record the capability the handshake reply advertised.
    pub fn set_supports_cancel(&self, supported: bool) {
        self.supports_cancel.store(supported, Ordering::Release);
    }

    /// Send one versioned request and decode the enveloped response.
    pub fn request(
        &self,
        request_id: u64,
        body: request::Body,
    ) -> Result<response::Body, IpcError> {
        // Hold the round-trip slot, never the environment's sidecar lock.
        let _slot = lock(&self.slot);

        if self.dead.load(Ordering::SeqCst) {
            return Err(IpcError::Closed);
        }

        let in_flight = InFlight::from_body(request_id, &body);
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(request_id, sender);

        // Re-check after registering so a reader that exited concurrently
        // wakes this waiter instead of leaving it to run out its deadline.
        if self.dead.load(Ordering::SeqCst) {
            lock(&self.pending).remove(&request_id);
            return Err(IpcError::Closed);
        }

        // Publish the target before the frame goes out, so an out-of-band
        // cancel can find it as soon as the request is on the wire.
        lock(&self.in_flight).replace(in_flight);

        if let Err(error) = self.write(&request.encode_to_vec()) {
            lock(&self.pending).remove(&request_id);
            self.clear_in_flight(request_id);
            return Err(error);
        }

        let response = match self.wait(&receiver) {
            Ok(response) => response,
            Err(error) => {
                lock(&self.pending).remove(&request_id);
                self.clear_in_flight(request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline loses the session: kill and reap now
                    // so later calls fail fast (ADR 0002 decision 2).
                    self.terminate();
                }
                return Err(error);
            }
        };
        self.clear_in_flight(request_id);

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

    /// Write one frame; the writer mutex keeps frames whole.
    fn write(&self, payload: &[u8]) -> Result<(), IpcError> {
        let mut guard = lock(&self.writer);
        let writer = guard.as_mut().ok_or(IpcError::Closed)?;
        writer.send_frame(payload)
    }

    /// Clear the in-flight record if it still names this request.
    fn clear_in_flight(&self, request_id: u64) {
        let mut in_flight = lock(&self.in_flight);
        if in_flight.is_some_and(|record| record.request_id == request_id) {
            *in_flight = None;
        }
    }

    /// Cancel the in-flight request `target` names, without taking the
    /// round-trip slot (ADR 0002 decision 4).
    ///
    /// The frame goes out only when the sidecar advertised support and the
    /// target matches the in-flight record.
    pub fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        let in_flight = *lock(&self.in_flight);
        let supports_cancel = self.supports_cancel.load(Ordering::Acquire);
        match plan_cancel(in_flight, target, supports_cancel) {
            CancelPlan::NoOperation => CancelOutcome::NoOperation,
            CancelPlan::Unsupported => CancelOutcome::Unsupported,
            CancelPlan::Send { target_request_id } => {
                self.send_cancel(request_id, target_request_id)
            }
        }
    }

    /// Write one `CancelRequest` and wait for its acknowledgement under the
    /// per-request deadline.
    fn send_cancel(&self, request_id: u64, target_request_id: u64) -> CancelOutcome {
        if self.dead.load(Ordering::SeqCst) {
            return CancelOutcome::Transport;
        }

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(request::Body::Cancel(CancelRequest { target_request_id })),
        };
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(request_id, sender);

        if self.dead.load(Ordering::SeqCst) {
            lock(&self.pending).remove(&request_id);
            return CancelOutcome::Transport;
        }
        if self.write(&request.encode_to_vec()).is_err() {
            lock(&self.pending).remove(&request_id);
            return CancelOutcome::Transport;
        }

        let result = wait_for(&receiver, self.timeout);
        if result.is_err() {
            lock(&self.pending).remove(&request_id);
            if matches!(result, Err(IpcError::Timeout { .. } | IpcError::Closed)) {
                // A missed acknowledgement loses the session, like any other
                // deadline (ADR 0002 decision 2).
                self.terminate();
            }
        }
        cancel_outcome(result, request_id, target_request_id)
    }

    /// Wait for the reader thread to route this request's response.
    fn wait(&self, receiver: &Receiver<Response>) -> Result<Response, IpcError> {
        wait_for(receiver, self.timeout)
    }

    /// Terminate and reap the child, stop the reader, and close the pipes.
    ///
    /// Idempotent and error-swallowing, so it is safe from `Drop` and from any
    /// thread that holds a cloned handle.
    pub fn shutdown(&self) {
        self.terminate();
    }

    fn terminate(&self) {
        self.dead.store(true, Ordering::SeqCst);
        // Kill and reap first: closing the child's stdin reader end unblocks a
        // writer stuck in `send_frame` on a full pipe, so taking the writer lock
        // below cannot deadlock against an in-progress write.
        if let Some(mut child) = lock(&self.child).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Dropping the writer closes stdin, so a healthy sidecar that is still
        // reading sees EOF.
        let _ = lock(&self.writer).take();
        // Wake every waiter with `Disconnected` rather than a deadline.
        lock(&self.pending).clear();
        *lock(&self.in_flight) = None;
        if let Some(handle) = lock(&self.reader).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// Wait for a response on `receiver` under the per-request deadline.
fn wait_for(
    receiver: &Receiver<Response>,
    timeout: Option<Duration>,
) -> Result<Response, IpcError> {
    match timeout {
        Some(deadline) => match receiver.recv_timeout(deadline) {
            Ok(response) => Ok(response),
            Err(RecvTimeoutError::Timeout) => Err(IpcError::Timeout {
                deadline_ms: u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
            }),
            Err(RecvTimeoutError::Disconnected) => Err(IpcError::Closed),
        },
        None => receiver.recv().map_err(|_| IpcError::Closed),
    }
}

/// Hand a response to the waiter for its request id.
///
/// With a single waiter, a mismatched id is routed to it so the waiter's echo
/// check reports a protocol error instead of a deadline. That fallback does not
/// apply while a cancel waiter is also registered: each response then goes only
/// to its own id.
fn dispatch_response(waiters: &mut HashMap<u64, Sender<Response>>, response: Response) {
    if let Some(sender) = waiters.remove(&response.request_id) {
        let _ = sender.send(response);
    } else if waiters.len() == 1 {
        let id = *waiters.keys().next().expect("one waiter");
        if let Some(sender) = waiters.remove(&id) {
            let _ = sender.send(response);
        }
    }
    // Otherwise the request already gave up; drop the late response.
}

/// Map a completed cancel exchange onto its outcome.
fn cancel_outcome(
    result: Result<Response, IpcError>,
    request_id: u64,
    target_request_id: u64,
) -> CancelOutcome {
    let response = match result {
        Ok(response) => response,
        // A closed pipe or a missed acknowledgement is a transport failure;
        // the caller reports `08001` (ADR 0002 decision 4).
        Err(_) => return CancelOutcome::Transport,
    };
    if response.protocol_version != PROTOCOL_VERSION || response.request_id != request_id {
        return malformed_cancel();
    }
    match response.body {
        Some(response::Body::Cancel(cancel)) if cancel.target_request_id == target_request_id => {
            if cancel.success {
                CancelOutcome::Accepted
            } else {
                CancelOutcome::Rejected {
                    sql_state: if cancel.sql_state.is_empty() {
                        "HY000".to_owned()
                    } else {
                        cancel.sql_state
                    },
                    message: if cancel.error_message.is_empty() {
                        "The sidecar rejected the cancellation".to_owned()
                    } else {
                        cancel.error_message
                    },
                }
            }
        }
        _ => malformed_cancel(),
    }
}

fn malformed_cancel() -> CancelOutcome {
    CancelOutcome::Rejected {
        sql_state: "HY000".to_owned(),
        message: "The sidecar returned an unexpected cancel response".to_owned(),
    }
}

/// Decode responses and hand each to the waiter registered for its id.
///
/// On any read or decode failure the loop stops, marks the transport dead, and
/// clears the pending map so waiters fail promptly.
fn read_loop(mut reader: PipeReader, pending: Pending, dead: Arc<AtomicBool>) {
    while let Ok(payload) = reader.recv_frame() {
        let response = match Response::decode(payload.as_slice()) {
            Ok(response) => response,
            Err(_) => break,
        };

        let mut waiters = lock(&pending);
        dispatch_response(&mut waiters, response);
    }

    dead.store(true, Ordering::SeqCst);
    lock(&pending).clear();
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::CancelResponse;

    fn in_flight(request_id: u64, connection_id: u64, statement_id: Option<u64>) -> InFlight {
        InFlight {
            request_id,
            connection_id: Some(connection_id),
            statement_id,
        }
    }

    fn cancel_response(request_id: u64, target_request_id: u64, success: bool) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id,
                accepted: true,
                success,
                sql_state: if success {
                    String::new()
                } else {
                    "HY008".to_owned()
                },
                error_message: String::new(),
            })),
        }
    }

    #[test]
    fn idle_cancel_is_a_success_without_a_frame() {
        for target in [
            CancelTarget::Connection(7),
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        ] {
            assert_eq!(plan_cancel(None, target, false), CancelPlan::NoOperation);
            assert_eq!(plan_cancel(None, target, true), CancelPlan::NoOperation);
        }
        assert_eq!(CancelOutcome::NoOperation.sql_state(), None);
    }

    #[test]
    fn a_mismatched_target_is_a_success_without_a_frame() {
        let record = in_flight(1, 7, Some(9));

        assert_eq!(
            plan_cancel(Some(record), CancelTarget::Connection(8), true),
            CancelPlan::NoOperation,
            "a different connection is not cancelled"
        );
        assert_eq!(
            plan_cancel(
                Some(record),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 10,
                },
                true,
            ),
            CancelPlan::NoOperation,
            "a different statement is not cancelled"
        );
    }

    #[test]
    fn unsupported_in_flight_cancel_is_hyc00() {
        let connection = in_flight(1, 7, None);
        assert_eq!(
            plan_cancel(Some(connection), CancelTarget::Connection(7), false),
            CancelPlan::Unsupported
        );
        assert_eq!(CancelOutcome::Unsupported.sql_state(), Some("HYC00"));

        let statement = in_flight(2, 7, Some(9));
        assert_eq!(
            plan_cancel(
                Some(statement),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 9,
                },
                false,
            ),
            CancelPlan::Unsupported
        );
    }

    #[test]
    fn a_statement_cancel_is_an_advisory_success_when_supported() {
        let record = in_flight(1, 7, Some(9));

        assert_eq!(
            plan_cancel(
                Some(record),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 9,
                },
                true,
            ),
            CancelPlan::NoOperation
        );
    }

    #[test]
    fn a_supported_connection_cancel_targets_the_in_flight_request() {
        let record = in_flight(42, 7, None);

        assert_eq!(
            plan_cancel(Some(record), CancelTarget::Connection(7), true),
            CancelPlan::Send {
                target_request_id: 42
            }
        );
    }

    #[test]
    fn cancel_responses_route_by_their_request_id() {
        let mut waiters = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        waiters.insert(1, data_sender);
        waiters.insert(2, cancel_sender);

        dispatch_response(&mut waiters, cancel_response(2, 1, true));

        assert!(
            data_receiver.try_recv().is_err(),
            "the data waiter must not receive the cancel acknowledgement"
        );
        let routed = cancel_receiver
            .try_recv()
            .expect("the cancel waiter receives its response");
        assert_eq!(routed.request_id, 2);
        assert_eq!(cancel_outcome(Ok(routed), 2, 1), CancelOutcome::Accepted);
    }

    #[test]
    fn a_cancel_ack_timeout_is_a_transport_failure() {
        let (_sender, receiver) = mpsc::channel::<Response>();
        let error =
            wait_for(&receiver, Some(Duration::from_millis(5))).expect_err("the ack must time out");
        assert!(matches!(error, IpcError::Timeout { .. }));

        let outcome = cancel_outcome(Err(error), 2, 1);
        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(outcome.sql_state(), Some("08001"));
    }

    #[test]
    fn a_failed_cancel_reply_reports_its_sqlstate() {
        assert_eq!(
            cancel_outcome(Ok(cancel_response(2, 1, false)), 2, 1),
            CancelOutcome::Rejected {
                sql_state: "HY008".to_owned(),
                message: "The sidecar rejected the cancellation".to_owned(),
            }
        );

        // A reply for another request id is a protocol failure, not acceptance.
        assert_eq!(
            cancel_outcome(Ok(cancel_response(3, 1, true)), 2, 1),
            malformed_cancel()
        );
    }
}
