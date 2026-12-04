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

use flex_odbc_proto::{Request, Response, request, response};
use prost::Message;

use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::ipc::pipe::{PipeReader, PipeTransport, PipeWriter};
use crate::platform::CommandSpec;

/// Responses awaiting their waiter, keyed by the request id they answer.
type Pending = Arc<Mutex<HashMap<u64, Sender<Response>>>>;

pub struct Sidecar {
    child: Mutex<Option<Child>>,
    writer: Mutex<Option<PipeWriter>>,
    pending: Pending,
    /// Set when the reader thread stops or the deadline fires.
    dead: Arc<AtomicBool>,
    /// One data request in flight per environment (ADR 0002 decision 1).
    slot: Mutex<()>,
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
            reader: Mutex::new(Some(handle)),
            timeout,
        })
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

        if let Err(error) = self.write(&request.encode_to_vec()) {
            lock(&self.pending).remove(&request_id);
            return Err(error);
        }

        let response = match self.wait(&receiver) {
            Ok(response) => response,
            Err(error) => {
                lock(&self.pending).remove(&request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline loses the session: kill and reap now
                    // so later calls fail fast (ADR 0002 decision 2).
                    self.terminate();
                }
                return Err(error);
            }
        };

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

    /// Wait for the reader thread to route this request's response.
    fn wait(&self, receiver: &Receiver<Response>) -> Result<Response, IpcError> {
        match self.timeout {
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
        if let Some(sender) = waiters.remove(&response.request_id) {
            let _ = sender.send(response);
        } else if waiters.len() == 1 {
            // With a single outstanding request, route a mismatched id to it so
            // the waiter's echo check reports a protocol error instead of a
            // deadline.
            let id = *waiters.keys().next().expect("one waiter");
            if let Some(sender) = waiters.remove(&id) {
                let _ = sender.send(response);
            }
        }
        // Otherwise the request already gave up; drop the late response.
    }

    dead.store(true, Ordering::SeqCst);
    lock(&pending).clear();
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
