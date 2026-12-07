//! Pipe transport over a child process's stdin/stdout.

use std::io::{BufReader, Read, Write};
use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard};

use flex_odbc_proto::{Request, Response};
use prost::Message;

use crate::error::IpcError;
use crate::ipc::frame::{read_frame, write_frame};
use crate::ipc::{SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport};

pub struct PipeTransport<W: Write, R: Read> {
    writer: W,
    reader: BufReader<R>,
    abort: Box<dyn SessionAbort>,
}

impl<W: Write, R: Read> PipeTransport<W, R> {
    pub fn new(writer: W, reader: R, abort: Box<dyn SessionAbort>) -> Self {
        Self {
            writer,
            reader: BufReader::new(reader),
            abort,
        }
    }
}

/// The pipe's abort action: kill and reap the sidecar tree.
///
/// The spawned child and its job live here after the supervisor's spawn splits
/// the transport; spawn error paths call this action too. `abort` takes both, so a
/// second call is a no-op.
pub struct PipeAbort {
    child: Arc<Mutex<Option<Child>>>,
    job: Arc<Mutex<Option<crate::platform::Job>>>,
}

impl PipeAbort {
    pub fn new(
        child: Arc<Mutex<Option<Child>>>,
        job: Arc<Mutex<Option<crate::platform::Job>>>,
    ) -> Self {
        Self { child, job }
    }
}

impl SessionAbort for PipeAbort {
    fn abort(&self) {
        // Terminate the tree first so a wrapper's grandchild releases stdout.
        if let Some(job) = lock(&self.job).take() {
            job.terminate();
        }
        if let Some(mut child) = lock(&self.child).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The write half of a pipe transport.
pub struct PipeWriter<W: Write> {
    writer: W,
}

impl<W: Write> PipeWriter<W> {
    pub fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        write_frame(&mut self.writer, &request.encode_to_vec())?;
        Ok(())
    }
}

/// The read half of a pipe transport.
pub struct PipeReader<R: Read> {
    reader: BufReader<R>,
}

impl<R: Read> PipeReader<R> {
    pub fn recv(&mut self) -> Result<Response, IpcError> {
        let payload = read_frame(&mut self.reader)?;
        Ok(Response::decode(payload.as_slice())?)
    }
}

impl<W: Write + Send + 'static, R: Read + Send + 'static> SessionTransport for PipeTransport<W, R> {
    fn into_split(self: Box<Self>) -> SessionParts {
        let Self {
            writer,
            reader,
            abort,
        } = *self;
        SessionParts {
            sender: Box::new(PipeWriter { writer }),
            receiver: Box::new(PipeReader { reader }),
            abort,
        }
    }
}

impl<W: Write + Send + 'static> SessionSender for PipeWriter<W> {
    fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        PipeWriter::send(self, request)
    }
}

impl<R: Read + Send + 'static> SessionReceiver for PipeReader<R> {
    fn recv(&mut self) -> Result<Response, IpcError> {
        PipeReader::recv(self)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Write};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};

    use flex_odbc_proto::{CancelRequest, CancelResponse, request, response};

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;

    struct NoopAbort;

    impl SessionAbort for NoopAbort {
        fn abort(&self) {}
    }

    /// A `Write` half that appends into a shared in-test wire buffer.
    struct WireSink(Arc<Mutex<Vec<u8>>>);

    impl Write for WireSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("wire lock").extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A `Read` half that reads a shared in-test wire buffer from the start.
    struct WireSource {
        bytes: Arc<Mutex<Vec<u8>>>,
        position: usize,
    }

    impl Read for WireSource {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let bytes = self.bytes.lock().expect("wire lock");
            let remaining = &bytes[self.position..];
            let len = remaining.len().min(buf.len());
            buf[..len].copy_from_slice(&remaining[..len]);
            self.position += len;
            Ok(len)
        }
    }

    fn request() -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(request::Body::Cancel(CancelRequest {
                target_request_id: 3,
            })),
        }
    }

    fn response() -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id: 3,
                accepted: true,
                success: true,
                sql_state: String::new(),
                error_message: String::new(),
            })),
        }
    }

    #[test]
    fn request_round_trips_through_the_pipe_codec() {
        let request = request();
        let mut wire = Vec::new();
        PipeWriter { writer: &mut wire }
            .send(&request)
            .expect("send request");

        let payload = read_frame(&mut Cursor::new(wire)).expect("read frame");
        let decoded = Request::decode(payload.as_slice()).expect("decode request");
        assert_eq!(decoded, request);
    }

    #[test]
    fn response_round_trips_through_the_pipe_codec() {
        let response = response();
        let mut wire = Vec::new();
        write_frame(&mut wire, &response.encode_to_vec()).expect("write response");

        let mut reader = PipeReader {
            reader: BufReader::new(Cursor::new(wire)),
        };
        assert_eq!(reader.recv().expect("recv response"), response);
    }

    #[test]
    fn session_seam_round_trips_a_request_and_response() {
        let request = request();
        let response = response();
        let request_wire = Arc::new(Mutex::new(Vec::new()));
        let response_wire = Arc::new(Mutex::new(Vec::new()));

        let transport: Box<dyn SessionTransport> = Box::new(PipeTransport::new(
            WireSink(Arc::clone(&request_wire)),
            WireSource {
                bytes: Arc::clone(&response_wire),
                position: 0,
            },
            Box::new(NoopAbort),
        ));
        let parts = transport.into_split();
        let mut sender = parts.sender;
        let mut receiver = parts.receiver;

        sender.send(&request).expect("send request");

        let request_bytes = request_wire.lock().expect("wire lock").clone();
        let payload = read_frame(&mut Cursor::new(request_bytes)).expect("read request frame");
        let decoded = Request::decode(payload.as_slice()).expect("decode request");
        assert_eq!(decoded, request);

        write_frame(
            &mut *response_wire.lock().expect("wire lock"),
            &response.encode_to_vec(),
        )
        .expect("write response frame");

        assert_eq!(receiver.recv().expect("recv response"), response);
    }

    #[test]
    fn pipe_abort_takes_and_kills_the_child_once() {
        // This proves the slot is taken and the child killed. Reaping (the
        // `wait` after `kill`) cannot be observed through `std` once the
        // `Child` moves into the slot; the kill-and-reap integration guarantee
        // is covered by
        // `test-harness/tests/ipc_deadline.rs::blocked_frame_write_is_bounded_by_the_deadline`
        // (`process_exited`).
        let mut child = Command::new("cmd")
            .args(["/c", "ping -n 30 127.0.0.1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn a long-running child");
        assert!(
            child.try_wait().expect("query child").is_none(),
            "the child starts alive"
        );

        let job = crate::platform::Job::create().ok();
        if let Some(job) = &job {
            let _ = job.assign(&child);
        }
        let child_slot = Arc::new(Mutex::new(Some(child)));
        let job_slot = Arc::new(Mutex::new(job));
        let abort = PipeAbort::new(Arc::clone(&child_slot), Arc::clone(&job_slot));

        abort.abort();

        assert!(
            child_slot.lock().expect("child lock").is_none(),
            "abort takes the child out of the slot promptly"
        );
        // A second abort has nothing left to take and returns.
        abort.abort();
        assert!(child_slot.lock().expect("child lock").is_none());
    }
}
