//! Sidecar process lifecycle and request/response.
//!
//! A [`Sidecar`] composes two halves. A [`Session`] holds the
//! transport-agnostic dispatch state, and a [`ProcessSupervisor`] owns the
//! spawned child, its job, the transport abort action, and the reader and
//! writer threads. The supervisor shares the session with both threads.
//!
//! The environment clones this handle so the registry lock is never held across
//! a round trip (ADR 0002 decision 3).

use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{CancelRequest, Request, request, response};

use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::platform::CommandSpec;
use crate::session::{self, InFlight, Session, WaiterKind};
use crate::supervisor::ProcessSupervisor;

pub use crate::session::{CancelOutcome, CancelTarget};

pub struct Sidecar {
    /// Pending waiters, round-trip slots, in-flight record, and deadline policy,
    /// shared with the reader and writer threads.
    session: Arc<Session>,
    /// The child process, its threads, and the abort action that kills it.
    process: ProcessSupervisor,
}

impl Sidecar {
    pub fn spawn(spec: &CommandSpec, timeout: Option<Duration>) -> Result<Self, SidecarError> {
        let session = Arc::new(Session::new(timeout));
        let process = ProcessSupervisor::spawn(spec, Arc::clone(&session))?;
        Ok(Self { session, process })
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
        let sent = self
            .process
            .write_after(request, || self.session.publish_in_flight(in_flight))
            .is_ok();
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
        if self.process.write(request).is_err() {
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
        self.process.close_writer();
        // Kill the tree before joining. Aborting the transport closes the pipe,
        // which unblocks both a writer stuck in `write_all` and the reader
        // blocked on stdout.
        self.process.abort();
        // Wake every waiter with `Disconnected` rather than a deadline.
        self.session.wake_waiters();
        self.session.clear_in_flight();
    }

    fn terminate(&self) {
        self.abort_session();
        // Join the writer first: the abort above unblocks a blocked write.
        self.process.join();
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver};

    use flex_odbc_proto::ConnectRequest;

    use crate::ipc::SessionAbort;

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
        let sidecar = Sidecar {
            session: Arc::new(Session::new(timeout)),
            process: ProcessSupervisor::from_parts(Box::new(RecordingAbort(aborts)), writer),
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
            sidecar.process.writer_thread_is_running(),
            "the deadline aborts through the seam without joining the writer thread"
        );
        assert!(
            sidecar.process.reader_is_running(),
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
            sidecar.process.writer_thread_is_running(),
            "the missed acknowledgement aborts through the seam without joining the writer thread"
        );
        assert!(
            sidecar.process.reader_is_running(),
            "the missed acknowledgement aborts through the seam without joining the reader thread"
        );
    }
}
