//! Sidecar session supervision.
//!
//! A [`SessionSupervisor`] owns the transport half of a sidecar connection: the
//! split send and receive halves, the transport abort action, the writer queue,
//! the reader and writer threads, and the [`SessionFate`] the transport selects
//! for a missed deadline. The protocol half lives in
//! [`crate::session::Session`], which the supervisor shares with both threads.
//!
//! The pipe constructor spawns the sidecar with `std::process::Command`. Its
//! stderr is kept separate from stdout because stdout carries the framed
//! protobuf stream: anything a sidecar prints there would be read as a frame.
//!
//! One reader thread owns the receive half and dispatches each response to its
//! waiter by `request_id`; a writer thread owns the send half and writes queued
//! requests in order, so a caller never blocks in a message write without a
//! deadline. The environment clones the sidecar handle so the registry lock is
//! never held across a round trip (ADR 0002 decision 3).

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use flex_odbc_proto::Request;

use crate::error::{IpcError, SidecarError};
use crate::ipc::pipe::{PipeAbort, PipeTransport};
use crate::ipc::{SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport};
use crate::platform::CommandSpec;
use crate::session::{Session, lock};

/// How a missed `ipc.timeout.ms` deadline affects the session (ADR 0007 §3).
#[derive(Clone, Copy)]
pub(crate) enum SessionFate {
    /// The pipe cannot interrupt a blocking read, so kill and reap the child.
    KillsSession,
    /// gRPC can cancel the RPC, so the session stays usable.
    #[cfg(feature = "grpc")]
    AbortsRequest,
}

pub(crate) struct SessionSupervisor {
    /// The action a missed deadline takes for this transport.
    fate: SessionFate,
    /// The transport's abort and close action. For the pipe it owns the child
    /// and its job after spawn.
    abort: Box<dyn SessionAbort>,
    /// Requests queued for the writer thread. Only this thread touches the
    /// transport, so messages stay atomic and FIFO.
    writer: Mutex<Option<Sender<Request>>>,
    reader: Mutex<Option<JoinHandle<()>>>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
}

impl SessionSupervisor {
    /// Spawn the pipe sidecar and supervise its stdin/stdout session.
    pub(crate) fn pipe(spec: &CommandSpec, session: Arc<Session>) -> Result<Self, SidecarError> {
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
        Self::start(transport, SessionFate::KillsSession, session)
    }

    /// Connect to the gRPC sidecar the plan names and supervise its channel
    /// session.
    #[cfg(feature = "grpc")]
    pub(crate) fn grpc(
        plan: &crate::transport::GrpcClientPlan,
        session: Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect(plan)?;
        Self::start(Box::new(transport), SessionFate::AbortsRequest, session)
    }

    /// A plaintext channel for the transport tests.
    #[cfg(all(test, feature = "grpc"))]
    pub(crate) fn grpc_plaintext(
        endpoint: &str,
        session: Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect_plaintext(endpoint)
            .map_err(SidecarError::Connect)?;
        Self::start(Box::new(transport), SessionFate::AbortsRequest, session)
    }

    /// Split the transport seam and start the writer and reader threads.
    fn start(
        transport: Box<dyn SessionTransport>,
        fate: SessionFate,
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
                // The transport is already open; dropping the sender ends the
                // writer thread and closing unblocks it.
                drop(request_sender);
                abort.close();
                let _ = writer_thread.join();
                return Err(SidecarError::Spawn(error));
            }
        };

        Ok(Self {
            fate,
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
    pub(crate) fn write(&self, request: Request) -> Result<(), IpcError> {
        self.write_after(request, || {})
    }

    /// Enqueue one request, running `publish` under the same short writer lock.
    ///
    /// This keeps the in-flight record visible before the writer can take the
    /// request, so a concurrent cancel cannot be written before the request it
    /// targets. `publish` runs only when a writer is still attached.
    pub(crate) fn write_after(
        &self,
        request: Request,
        publish: impl FnOnce(),
    ) -> Result<(), IpcError> {
        let sender = lock(&self.writer);
        let sender = sender.as_ref().ok_or(IpcError::Closed)?;
        publish();
        sender.send(request).map_err(|_| IpcError::Closed)
    }

    /// Stop queueing requests by dropping the writer channel's sender.
    ///
    /// The sender sits behind a short mutex and the channel is unbounded, so
    /// this cannot wait behind a writer that is blocked on a full pipe.
    pub(crate) fn close_writer(&self) {
        let _ = lock(&self.writer).take();
    }

    /// Apply the transport's deadline policy after a missed request or cancel
    /// acknowledgement.
    pub(crate) fn deadline_missed(&self, session: &Session) {
        match self.fate {
            SessionFate::KillsSession => self.kill_session(session),
            #[cfg(feature = "grpc")]
            SessionFate::AbortsRequest => self.abort.abort(),
        }
    }

    /// Terminate the transport and join the threads.
    ///
    /// Both transports close the transport for good: the pipe's default close
    /// kills and reaps the child, and gRPC cancels in-flight calls and wakes
    /// the reader with `Closed` so it exits. Idempotent.
    pub(crate) fn terminate(&self, session: &Session) {
        session.mark_dead();
        // Stop queueing first. The sender sits behind a short mutex and the
        // channel is unbounded, so this cannot wait behind a writer that is
        // blocked on a full pipe.
        self.close_writer();
        self.abort.close();
        session.wake_waiters();
        session.clear_in_flight();
        self.join();
    }

    /// The pipe's fate: kill and reap the sidecar and mark the session dead.
    ///
    /// Closing the transport unblocks both a writer stuck in `write_all` and
    /// the reader blocked on stdout.
    fn kill_session(&self, session: &Session) {
        session.mark_dead();
        self.close_writer();
        self.abort.abort();
        session.wake_waiters();
        session.clear_in_flight();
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

    /// A supervisor with finished thread handles, a live writer channel, and a
    /// caller-supplied abort action, so pipe policy can be tested without
    /// spawning a process.
    #[cfg(test)]
    pub(crate) fn from_parts(abort: Box<dyn SessionAbort>, writer: Sender<Request>) -> Self {
        Self {
            fate: SessionFate::KillsSession,
            abort,
            writer: Mutex::new(Some(writer)),
            reader: Mutex::new(Some(std::thread::spawn(|| {}))),
            writer_thread: Mutex::new(Some(std::thread::spawn(|| {}))),
        }
    }

    /// Run the per-request abort action directly, so the reader-loop fate can
    /// be tested without a deadline.
    #[cfg(all(test, feature = "grpc"))]
    pub(crate) fn abort_request(&self) {
        self.abort.abort();
    }

    #[cfg(test)]
    pub(crate) fn writer_thread_is_running(&self) -> bool {
        lock(&self.writer_thread).is_some()
    }

    #[cfg(test)]
    pub(crate) fn reader_is_running(&self) -> bool {
        lock(&self.reader).is_some()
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
/// already stopped waiting, so the reader discards it and keeps receiving. This
/// is how a gRPC timeout leaves the session usable. Every other receive error
/// or a clean EOF stops the loop and marks the transport dead, so waiters fail
/// promptly; a decode failure surfaces as `IpcError::Decode` from `recv`.
fn read_loop(mut receiver: Box<dyn SessionReceiver>, session: Arc<Session>) {
    loop {
        match receiver.recv() {
            Ok(response) => session.dispatch(response),
            Err(IpcError::Aborted) => continue,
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
