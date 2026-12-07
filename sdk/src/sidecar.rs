//! Sidecar process lifecycle and request/response.
//!
//! The sidecar is spawned with `std::process::Command`. Its stderr is kept
//! separate from stdout because stdout carries the framed protobuf stream:
//! anything a sidecar prints there would be read as a frame.
//!
//! One reader thread owns stdout and dispatches each response to its waiter by
//! `request_id`; a writer thread owns stdin and writes queued requests in
//! order, so a caller never blocks in a message write without a deadline. The
//! environment clones this handle so the registry lock is never held across a
//! round trip (ADR 0002 decision 3).

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use flex_odbc_proto::{CancelRequest, Request, Response, request, response};

use crate::error::{IpcError, SidecarError};
use crate::ipc::pipe::{PipeAbort, PipeTransport};
use crate::ipc::{
    PROTOCOL_VERSION, SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport,
};
use crate::platform::CommandSpec;

/// Which channel a pending response belongs to.
///
/// The lone-waiter fallback must not hand a cancel acknowledgement to a data
/// waiter (or vice versa), so waiters are tagged and the fallback only considers
/// waiters of the same kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaiterKind {
    Data,
    Cancel,
}

type Waiter = (WaiterKind, Sender<Response>);

/// Responses awaiting their waiter, keyed by the request id they answer.
type Pending = Arc<Mutex<HashMap<u64, Waiter>>>;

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
            request::Body::GetPrimaryKeys(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetStatistics(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetProcedures(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetProcedureColumns(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetTablePrivileges(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetColumnPrivileges(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetForeignKeys(request) => {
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
    /// The transport action a missed deadline requires. It owns the child and
    /// its job after spawn.
    abort: Box<dyn SessionAbort>,
    /// Requests queued for the writer thread. Only this thread touches the
    /// session, so messages stay atomic and FIFO.
    writer: Mutex<Option<Sender<Request>>>,
    pending: Pending,
    /// Set when the reader or writer thread stops, or the deadline fires.
    dead: Arc<AtomicBool>,
    /// One data request in flight per environment (ADR 0002 decision 1).
    slot: Mutex<()>,
    /// The request currently occupying `slot`, readable by cancel without the
    /// slot (ADR 0002 decision 3). Shared with the reader so dispatch can clear
    /// it as soon as the response arrives.
    in_flight: Arc<Mutex<Option<InFlight>>>,
    /// At most one cancel control request outstanding (ADR 0002 decision 4).
    cancel_slot: Mutex<()>,
    /// Whether the sidecar advertised `HelloResponse.supports_cancel`.
    supports_cancel: AtomicBool,
    reader: Mutex<Option<JoinHandle<()>>>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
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
        // Keep the child from outliving a crashed host (#22). Best-effort: an
        // environment must still allocate when the host is already inside a
        // job that refuses nesting.
        if let Err(error) = crate::platform::keep_child_on_host_exit(&child) {
            eprintln!("flex-odbc: could not bind the sidecar to the host job: {error}");
        }
        // A per-environment job reaps a wrapper's grandchildren, which can keep
        // the protocol pipe open if only the direct child is killed (F2).
        // Nested inside the host-exit job, which Windows 8+ allows. Best-effort
        // for the same reason.
        let job = match crate::platform::Job::create() {
            Ok(job) => match job.assign(&child) {
                Ok(()) => Some(job),
                Err(error) => {
                    eprintln!("flex-odbc: could not assign the sidecar to its job: {error}");
                    None
                }
            },
            Err(error) => {
                eprintln!("flex-odbc: could not create the sidecar job: {error}");
                None
            }
        };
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

        // The abort action owns the child and job; error paths below and the
        // sidecar's termination both go through it.
        let child = Arc::new(Mutex::new(Some(child)));
        let job = Arc::new(Mutex::new(job));
        let abort = Box::new(PipeAbort::new(Arc::clone(&child), Arc::clone(&job)));

        let transport: Box<dyn SessionTransport> =
            Box::new(PipeTransport::new(stdin, stdout, abort));
        let SessionParts {
            sender: session_sender,
            receiver: session_receiver,
            abort,
        } = transport.into_split();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let dead = Arc::new(AtomicBool::new(false));
        let in_flight: Arc<Mutex<Option<InFlight>>> = Arc::new(Mutex::new(None));

        // The writer thread is the only writer, so messages stay atomic and
        // FIFO. Enqueueing is non-blocking even when the sidecar has stopped
        // reading.
        let (request_sender, request_receiver) = mpsc::channel::<Request>();
        let writer_dead = Arc::clone(&dead);
        let writer_pending = Arc::clone(&pending);
        let writer_thread = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-writer".to_owned())
            .spawn(move || {
                write_loop(
                    session_sender,
                    request_receiver,
                    writer_dead,
                    writer_pending,
                )
            }) {
            Ok(handle) => handle,
            Err(error) => {
                abort.abort();
                return Err(SidecarError::Spawn(error));
            }
        };

        let reader_pending = Arc::clone(&pending);
        let reader_dead = Arc::clone(&dead);
        let reader_in_flight = Arc::clone(&in_flight);
        let reader_handle = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-reader".to_owned())
            .spawn(move || {
                read_loop(
                    session_receiver,
                    reader_pending,
                    reader_dead,
                    reader_in_flight,
                )
            }) {
            Ok(handle) => handle,
            Err(error) => {
                // The child is already running; dropping the sender ends the
                // writer thread and aborting the session unblocks it.
                drop(request_sender);
                abort.abort();
                let _ = writer_thread.join();
                return Err(SidecarError::Spawn(error));
            }
        };

        Ok(Self {
            abort,
            writer: Mutex::new(Some(request_sender)),
            pending,
            dead,
            slot: Mutex::new(()),
            in_flight,
            cancel_slot: Mutex::new(()),
            supports_cancel: AtomicBool::new(false),
            reader: Mutex::new(Some(reader_handle)),
            writer_thread: Mutex::new(Some(writer_thread)),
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
        lock(&self.pending).insert(request_id, (WaiterKind::Data, sender));

        // Re-check after registering so a reader that exited concurrently
        // wakes this waiter instead of leaving it to run out its deadline.
        if self.dead.load(Ordering::SeqCst) {
            lock(&self.pending).remove(&request_id);
            return Err(IpcError::Closed);
        }

        // Publish the in-flight record and enqueue the request under the same
        // short lock. Enqueueing is non-blocking, so the caller is never stuck
        // in a write; a concurrent cancel goes through the same channel, so
        // its request cannot be written before the request it targets.
        let sent = {
            let sender = lock(&self.writer);
            match sender.as_ref() {
                Some(sender) => {
                    lock(&self.in_flight).replace(in_flight);
                    sender.send(request).is_ok()
                }
                None => false,
            }
        };
        if !sent {
            lock(&self.pending).remove(&request_id);
            self.clear_in_flight(request_id);
            return Err(IpcError::Closed);
        }

        let response = match self.wait(&receiver) {
            Ok(response) => response,
            Err(error) => {
                lock(&self.pending).remove(&request_id);
                self.clear_in_flight(request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline loses the session: abort through the
                    // seam now so later calls fail fast (ADR 0002 decision 2).
                    self.abort_session();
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

    /// Enqueue one request for the writer thread.
    ///
    /// The short writer mutex serializes enqueueing with the request path, so
    /// a cancel request cannot overtake the data request it targets. Enqueueing
    /// is non-blocking and the writer thread keeps messages whole.
    fn write(&self, request: Request) -> Result<(), IpcError> {
        let sender = lock(&self.writer);
        let sender = sender.as_ref().ok_or(IpcError::Closed)?;
        sender.send(request).map_err(|_| IpcError::Closed)
    }

    /// Clear the in-flight record if it still names this request.
    fn clear_in_flight(&self, request_id: u64) {
        clear_in_flight_record(&self.in_flight, request_id);
    }

    /// Cancel the in-flight request `target` names, without taking the
    /// round-trip slot (ADR 0002 decision 4).
    ///
    /// The request goes out only when the sidecar advertised support and the
    /// target matches the in-flight record.
    pub fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        let in_flight = *lock(&self.in_flight);
        let supports_cancel = self.supports_cancel.load(Ordering::Acquire);
        match plan_cancel(in_flight, target, supports_cancel) {
            CancelPlan::NoOperation => CancelOutcome::NoOperation,
            CancelPlan::Unsupported => CancelOutcome::Unsupported,
            CancelPlan::Send { target_request_id } => {
                // At most one cancel control request may be outstanding. A
                // concurrent cancel is advisory: report success without a
                // frame rather than blocking or queueing (ADR 0002).
                let Some(_cancel_slot) = try_cancel_slot(&self.cancel_slot) else {
                    return CancelOutcome::NoOperation;
                };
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
        lock(&self.pending).insert(request_id, (WaiterKind::Cancel, sender));

        if self.dead.load(Ordering::SeqCst) {
            lock(&self.pending).remove(&request_id);
            return CancelOutcome::Transport;
        }
        if self.write(request).is_err() {
            lock(&self.pending).remove(&request_id);
            return CancelOutcome::Transport;
        }

        let result = wait_for(&receiver, self.timeout);
        if result.is_err() {
            lock(&self.pending).remove(&request_id);
            if matches!(result, Err(IpcError::Timeout { .. } | IpcError::Closed)) {
                // A missed acknowledgement loses the session, like any other
                // deadline (ADR 0002 decision 2).
                self.abort_session();
            }
        }
        cancel_outcome(result, request_id, target_request_id)
    }

    /// Wait for the reader thread to route this request's response.
    fn wait(&self, receiver: &Receiver<Response>) -> Result<Response, IpcError> {
        wait_for(receiver, self.timeout)
    }

    /// Terminate and reap the sidecar tree, stop the reader and writer threads,
    /// and close the pipes.
    ///
    /// Idempotent and error-swallowing, so it is safe from `Drop` and from any
    /// thread that holds a cloned handle.
    pub fn shutdown(&self) {
        self.terminate();
    }

    fn abort_session(&self) {
        self.dead.store(true, Ordering::SeqCst);
        // Stop queueing first. The sender sits behind a short mutex and the
        // channel is unbounded, so this cannot wait behind a writer that is
        // blocked on a full pipe.
        let _ = lock(&self.writer).take();
        // Kill the tree before joining. Aborting the transport closes the pipe,
        // which unblocks both a writer stuck in `write_all` and the reader
        // blocked on stdout.
        self.abort.abort();
        // Wake every waiter with `Disconnected` rather than a deadline.
        lock(&self.pending).clear();
        *lock(&self.in_flight) = None;
    }

    fn terminate(&self) {
        self.abort_session();
        // Join the writer first: the abort above unblocks a blocked write.
        if let Some(handle) = lock(&self.writer_thread).take() {
            let _ = handle.join();
        }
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
/// With a single waiter of the response's kind, a mismatched id is routed to it
/// so the waiter's echo check reports a protocol error instead of a deadline.
/// The fallback is limited to the same kind so a late cancel acknowledgement
/// cannot reach a data waiter (or the reverse); it also requires exactly one
/// waiter of that kind.
fn dispatch_response(waiters: &mut HashMap<u64, Waiter>, response: Response) {
    if let Some((_, sender)) = waiters.remove(&response.request_id) {
        let _ = sender.send(response);
        return;
    }

    let kind = match &response.body {
        Some(response::Body::Cancel(_)) => WaiterKind::Cancel,
        _ => WaiterKind::Data,
    };
    let sole = {
        let mut matching = waiters
            .iter()
            .filter(|(_, (waiter_kind, _))| *waiter_kind == kind);
        match (matching.next(), matching.next()) {
            (Some((id, _)), None) => Some(*id),
            _ => None,
        }
    };
    if let Some(id) = sole {
        if let Some((_, sender)) = waiters.remove(&id) {
            let _ = sender.send(response);
        }
    }
    // Otherwise the request already gave up; drop the late response.
}

/// Take the single cancel-control slot without blocking.
///
/// Returns `None` when another cancel is outstanding; a poisoned lock is
/// recovered rather than propagated across the FFI boundary.
fn try_cancel_slot(slot: &Mutex<()>) -> Option<MutexGuard<'_, ()>> {
    match slot.try_lock() {
        Ok(guard) => Some(guard),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Clear the in-flight record if it still names `request_id`.
fn clear_in_flight_record(in_flight: &Mutex<Option<InFlight>>, request_id: u64) {
    let mut record = lock(in_flight);
    if record.is_some_and(|in_flight| in_flight.request_id == request_id) {
        *record = None;
    }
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

/// Write queued requests to the session, in order.
///
/// This is the only writer, so messages stay whole and FIFO. A write error
/// means the connection is gone: mark the transport dead and wake every waiter,
/// exactly as the reader loop does. The loop also ends when `terminate` drops
/// the sender.
fn write_loop(
    mut sender: Box<dyn SessionSender>,
    receiver: Receiver<Request>,
    dead: Arc<AtomicBool>,
    pending: Pending,
) {
    while let Ok(request) = receiver.recv() {
        if sender.send(&request).is_err() {
            break;
        }
    }

    dead.store(true, Ordering::SeqCst);
    lock(&pending).clear();
}

/// Receive responses and hand each to the waiter registered for its id.
///
/// The in-flight record is cleared as soon as its response is dispatched, so a
/// cancel cannot target a request the reader already finished.
///
/// On any receive or decode failure the loop stops, marks the transport dead,
/// and clears the pending map so waiters fail promptly. A decode failure
/// surfaces as `IpcError::Decode` from `recv`.
fn read_loop(
    mut receiver: Box<dyn SessionReceiver>,
    pending: Pending,
    dead: Arc<AtomicBool>,
    in_flight: Arc<Mutex<Option<InFlight>>>,
) {
    while let Ok(response) = receiver.recv() {
        clear_in_flight_record(&in_flight, response.request_id);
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
    use flex_odbc_proto::{CancelResponse, ConnectRequest};
    use std::sync::atomic::AtomicUsize;

    /// Records how often the seam's abort action ran.
    struct RecordingAbort(Arc<AtomicUsize>);

    impl SessionAbort for RecordingAbort {
        fn abort(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A `Sidecar` with finished thread handles, a live writer channel, and a
    /// recording abort, so policy can be tested without spawning a process.
    ///
    /// The handles make `abort_session` (which leaves them for `terminate` or
    /// `Drop` to join) distinguishable from `terminate` (which joins and takes
    /// them) without blocking.
    fn test_sidecar(
        timeout: Option<Duration>,
        aborts: Arc<AtomicUsize>,
    ) -> (Sidecar, Receiver<Request>) {
        let (writer, requests) = mpsc::channel::<Request>();
        let reader = std::thread::spawn(|| {});
        let writer_thread = std::thread::spawn(|| {});
        let sidecar = Sidecar {
            abort: Box::new(RecordingAbort(aborts)),
            writer: Mutex::new(Some(writer)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            dead: Arc::new(AtomicBool::new(false)),
            slot: Mutex::new(()),
            in_flight: Arc::new(Mutex::new(None)),
            cancel_slot: Mutex::new(()),
            supports_cancel: AtomicBool::new(false),
            reader: Mutex::new(Some(reader)),
            writer_thread: Mutex::new(Some(writer_thread)),
            timeout,
        };
        (sidecar, requests)
    }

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
    fn only_one_cancel_can_hold_the_control_slot() {
        let slot = Mutex::new(());
        let first = try_cancel_slot(&slot).expect("the first cancel takes the slot");
        assert!(
            try_cancel_slot(&slot).is_none(),
            "a concurrent cancel is advisory and writes no frame"
        );

        drop(first);
        assert!(
            try_cancel_slot(&slot).is_some(),
            "the slot is reusable once the first cancel finishes"
        );
    }

    #[test]
    fn dispatching_a_response_clears_only_its_in_flight_record() {
        let record = Mutex::new(Some(in_flight(42, 7, None)));

        clear_in_flight_record(&record, 41);
        assert!(lock(&record).is_some(), "a different id is not cleared");

        clear_in_flight_record(&record, 42);
        assert!(lock(&record).is_none(), "the matching record is cleared");
    }

    #[test]
    fn cancel_responses_route_by_their_request_id() {
        let mut waiters = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        waiters.insert(1, (WaiterKind::Data, data_sender));
        waiters.insert(2, (WaiterKind::Cancel, cancel_sender));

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
    fn the_lone_waiter_fallback_does_not_cross_data_and_cancel() {
        // A mismatched data response must not reach a lone cancel waiter.
        let mut only_cancel = HashMap::new();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        only_cancel.insert(2, (WaiterKind::Cancel, cancel_sender));
        let data_response = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 3,
            body: Some(response::Body::Operation(Default::default())),
        };
        dispatch_response(&mut only_cancel, data_response);
        assert!(cancel_receiver.try_recv().is_err());
        assert_eq!(only_cancel.len(), 1, "the cancel waiter stays registered");

        // A mismatched cancel response must not reach a lone data waiter.
        let mut only_data = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        only_data.insert(1, (WaiterKind::Data, data_sender));
        dispatch_response(&mut only_data, cancel_response(2, 1, true));
        assert!(data_receiver.try_recv().is_err());
        assert_eq!(only_data.len(), 1, "the data waiter stays registered");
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

    #[test]
    fn a_request_deadline_aborts_through_the_seam() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) =
            test_sidecar(Some(Duration::from_millis(20)), Arc::clone(&aborts));

        let body = request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id: 7,
        });
        let error = match sidecar.request(1, body) {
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
            lock(&sidecar.writer_thread).is_some(),
            "the deadline aborts through the seam without joining the writer thread"
        );
        assert!(
            lock(&sidecar.reader).is_some(),
            "the deadline aborts through the seam without joining the reader thread"
        );
        assert!(lock(&sidecar.pending).is_empty());
        assert!(lock(&sidecar.in_flight).is_none());
    }

    #[test]
    fn a_cancel_ack_deadline_aborts_through_the_seam() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) =
            test_sidecar(Some(Duration::from_millis(20)), Arc::clone(&aborts));
        sidecar.set_supports_cancel(true);
        *lock(&sidecar.in_flight) = Some(in_flight(1, 7, None));

        let outcome = sidecar.cancel(2, CancelTarget::Connection(7));

        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(outcome.sql_state(), Some("08001"));
        assert!(lock(&sidecar.pending).is_empty());
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the missed acknowledgement aborts exactly once through the seam"
        );
        assert!(
            lock(&sidecar.writer_thread).is_some(),
            "the missed acknowledgement aborts through the seam without joining the writer thread"
        );
        assert!(
            lock(&sidecar.reader).is_some(),
            "the missed acknowledgement aborts through the seam without joining the reader thread"
        );
    }
}
