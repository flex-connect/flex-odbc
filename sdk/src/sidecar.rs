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

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use flex_odbc_proto::{CancelRequest, Request, request, response};

use crate::error::{IpcError, SidecarError};
use crate::ipc::pipe::{PipeAbort, PipeTransport};
use crate::ipc::{
    PROTOCOL_VERSION, SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport,
};
use crate::platform::CommandSpec;
use crate::session::{self, InFlight, Session, WaiterKind, lock};

pub use crate::session::{CancelOutcome, CancelTarget};

pub struct Sidecar {
    /// The transport action a missed deadline requires. It owns the child and
    /// its job after spawn.
    abort: Box<dyn SessionAbort>,
    /// Requests queued for the writer thread. Only this thread touches the
    /// transport, so messages stay atomic and FIFO.
    writer: Mutex<Option<Sender<Request>>>,
    /// Pending waiters, round-trip slots, in-flight record, and deadline policy,
    /// shared with the reader and writer threads.
    session: Arc<Session>,
    reader: Mutex<Option<JoinHandle<()>>>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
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
        let session = Arc::new(Session::new(timeout));

        // The writer thread is the only writer, so messages stay atomic and
        // FIFO. Enqueueing is non-blocking even when the sidecar has stopped
        // reading.
        let (request_sender, request_receiver) = mpsc::channel::<Request>();
        let writer_session = Arc::clone(&session);
        let writer_thread = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-writer".to_owned())
            .spawn(move || write_loop(session_sender, request_receiver, writer_session))
        {
            Ok(handle) => handle,
            Err(error) => {
                abort.abort();
                return Err(SidecarError::Spawn(error));
            }
        };

        let reader_session = Arc::clone(&session);
        let reader_handle = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-reader".to_owned())
            .spawn(move || read_loop(session_receiver, reader_session))
        {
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
            session,
            reader: Mutex::new(Some(reader_handle)),
            writer_thread: Mutex::new(Some(writer_thread)),
        })
    }

    /// Record the capability the handshake reply advertised.
    pub fn set_supports_cancel(&self, supported: bool) {
        self.session.set_supports_cancel(supported);
    }

    /// Send one versioned request and decode the enveloped response.
    pub fn request(
        &self,
        request_id: u64,
        body: request::Body,
    ) -> Result<response::Body, IpcError> {
        // Hold the round-trip slot, never the environment's sidecar lock.
        let _slot = self.session.request_slot();

        if self.session.is_dead() {
            return Err(IpcError::Closed);
        }

        let in_flight = InFlight::from_body(request_id, &body);
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        let receiver = self.session.register(request_id, WaiterKind::Data);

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
        let sent = {
            let sender = lock(&self.writer);
            match sender.as_ref() {
                Some(sender) => {
                    self.session.publish_in_flight(in_flight);
                    sender.send(request).is_ok()
                }
                None => false,
            }
        };
        if !sent {
            self.session.remove_waiter(request_id);
            self.session.clear_in_flight_if(request_id);
            return Err(IpcError::Closed);
        }

        let response = match self.session.wait(&receiver) {
            Ok(response) => response,
            Err(error) => {
                self.session.remove_waiter(request_id);
                self.session.clear_in_flight_if(request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline loses the session: abort through the
                    // seam now so later calls fail fast (ADR 0002 decision 2).
                    self.abort_session();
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

    /// Cancel the in-flight request `target` names, without taking the
    /// round-trip slot (ADR 0002 decision 4).
    ///
    /// The request goes out only when the sidecar advertised support and the
    /// target matches the in-flight record.
    pub fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        match self.session.plan_cancel(target) {
            session::CancelPlan::NoOperation => CancelOutcome::NoOperation,
            session::CancelPlan::Unsupported => CancelOutcome::Unsupported,
            session::CancelPlan::Send { target_request_id } => {
                // At most one cancel control request may be outstanding. A
                // concurrent cancel is advisory: report success without a
                // frame rather than blocking or queueing (ADR 0002).
                let Some(_cancel_slot) = self.session.try_cancel_slot() else {
                    return CancelOutcome::NoOperation;
                };
                self.send_cancel(request_id, target_request_id)
            }
        }
    }

    /// Write one `CancelRequest` and wait for its acknowledgement under the
    /// per-request deadline.
    fn send_cancel(&self, request_id: u64, target_request_id: u64) -> CancelOutcome {
        if self.session.is_dead() {
            return CancelOutcome::Transport;
        }

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(request::Body::Cancel(CancelRequest { target_request_id })),
        };
        let receiver = self.session.register(request_id, WaiterKind::Cancel);

        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }
        if self.write(request).is_err() {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }

        let result = self.session.wait(&receiver);
        if result.is_err() {
            self.session.remove_waiter(request_id);
            if matches!(result, Err(IpcError::Timeout { .. } | IpcError::Closed)) {
                // A missed acknowledgement loses the session, like any other
                // deadline (ADR 0002 decision 2).
                self.abort_session();
            }
        }
        session::cancel_outcome(result, request_id, target_request_id)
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
        self.session.mark_dead();
        // Stop queueing first. The sender sits behind a short mutex and the
        // channel is unbounded, so this cannot wait behind a writer that is
        // blocked on a full pipe.
        let _ = lock(&self.writer).take();
        // Kill the tree before joining. Aborting the transport closes the pipe,
        // which unblocks both a writer stuck in `write_all` and the reader
        // blocked on stdout.
        self.abort.abort();
        // Wake every waiter with `Disconnected` rather than a deadline.
        self.session.wake_waiters();
        self.session.clear_in_flight();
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

/// Write queued requests to the session, in order.
///
/// This is the only writer, so messages stay whole and FIFO. A write error
/// means the connection is gone: mark the transport dead and wake every waiter,
/// exactly as the reader loop does. The loop also ends when `terminate` drops
/// the sender.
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
/// On any receive or decode failure the loop stops, marks the transport dead,
/// and clears the pending map so waiters fail promptly. A decode failure
/// surfaces as `IpcError::Decode` from `recv`.
fn read_loop(mut receiver: Box<dyn SessionReceiver>, session: Arc<Session>) {
    while let Ok(response) = receiver.recv() {
        session.dispatch(response);
    }

    session.transport_stopped();
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::ConnectRequest;
    use std::sync::atomic::{AtomicUsize, Ordering};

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
            session: Arc::new(Session::new(timeout)),
            reader: Mutex::new(Some(reader)),
            writer_thread: Mutex::new(Some(writer_thread)),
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
        assert!(sidecar.session.pending_is_empty());
        assert!(sidecar.session.in_flight_is_none());
    }

    #[test]
    fn a_cancel_ack_deadline_aborts_through_the_seam() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) =
            test_sidecar(Some(Duration::from_millis(20)), Arc::clone(&aborts));
        sidecar.set_supports_cancel(true);
        sidecar.session.publish_in_flight(in_flight(1, 7, None));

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
            lock(&sidecar.writer_thread).is_some(),
            "the missed acknowledgement aborts through the seam without joining the writer thread"
        );
        assert!(
            lock(&sidecar.reader).is_some(),
            "the missed acknowledgement aborts through the seam without joining the reader thread"
        );
    }
}
