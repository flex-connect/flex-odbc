//! Pipe transport over a child process's stdin/stdout.

use std::io::BufReader;
use std::process::{ChildStdin, ChildStdout};

use crate::error::IpcError;
use crate::ipc::Transport;
use crate::ipc::frame::{read_frame, write_frame};

pub struct PipeTransport {
    writer: ChildStdin,
    reader: BufReader<ChildStdout>,
}

impl PipeTransport {
    pub fn new(writer: ChildStdin, reader: ChildStdout) -> Self {
        Self {
            writer,
            reader: BufReader::new(reader),
        }
    }

    /// Split the pipe into independently owned halves.
    ///
    /// The reader half moves to the sidecar's reader thread while the writer
    /// half stays behind a mutex, so reading and writing never share a lock.
    pub fn into_split(self) -> (PipeWriter, PipeReader) {
        let Self { writer, reader } = self;
        (PipeWriter { writer }, PipeReader { reader })
    }
}

/// The write half of a pipe transport.
pub struct PipeWriter {
    writer: ChildStdin,
}

impl PipeWriter {
    pub fn send_frame(&mut self, payload: &[u8]) -> Result<(), IpcError> {
        Ok(write_frame(&mut self.writer, payload)?)
    }
}

/// The read half of a pipe transport.
pub struct PipeReader {
    reader: BufReader<ChildStdout>,
}

impl PipeReader {
    pub fn recv_frame(&mut self) -> Result<Vec<u8>, IpcError> {
        Ok(read_frame(&mut self.reader)?)
    }
}

impl Transport for PipeTransport {
    fn send_frame(&mut self, payload: &[u8]) -> Result<(), IpcError> {
        Ok(write_frame(&mut self.writer, payload)?)
    }

    fn recv_frame(&mut self) -> Result<Vec<u8>, IpcError> {
        Ok(read_frame(&mut self.reader)?)
    }
}
