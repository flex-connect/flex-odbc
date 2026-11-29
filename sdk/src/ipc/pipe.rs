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
}

impl Transport for PipeTransport {
    fn send_frame(&mut self, payload: &[u8]) -> Result<(), IpcError> {
        Ok(write_frame(&mut self.writer, payload)?)
    }

    fn recv_frame(&mut self) -> Result<Vec<u8>, IpcError> {
        Ok(read_frame(&mut self.reader)?)
    }
}
