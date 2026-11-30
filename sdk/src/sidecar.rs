//! Sidecar process lifecycle and request/response.
//!
//! The sidecar is spawned with `std::process::Command`. Its stderr is kept
//! separate from stdout because stdout carries the framed protobuf stream:
//! anything a sidecar prints there would be read as a frame.

use std::process::{Child, Command, Stdio};

use flex_odbc_proto::{Request, Response, request, response};
use prost::Message;

use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::ipc::Transport;
use crate::ipc::pipe::PipeTransport;
use crate::platform::CommandSpec;

pub struct Sidecar {
    child: Option<Child>,
    transport: Option<PipeTransport>,
}

impl Sidecar {
    pub fn spawn(spec: &CommandSpec) -> Result<Self, SidecarError> {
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

        Ok(Self {
            child: Some(child),
            transport: Some(PipeTransport::new(stdin, stdout)),
        })
    }

    /// Send one versioned request and decode the enveloped response.
    pub fn request(
        &mut self,
        request_id: u64,
        body: request::Body,
    ) -> Result<response::Body, IpcError> {
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        let response: Response = self.exchange(&request)?;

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

    /// Send one request and decode the next response.
    fn exchange<Req, Resp>(&mut self, request: &Req) -> Result<Resp, IpcError>
    where
        Req: Message,
        Resp: Message + Default,
    {
        let transport = self.transport.as_mut().ok_or(IpcError::Closed)?;
        transport.send_frame(&request.encode_to_vec())?;
        let payload = transport.recv_frame()?;
        Ok(Resp::decode(payload.as_slice())?)
    }

    /// Terminate and reap the child, then close the pipes.
    ///
    /// Idempotent and error-swallowing so it is safe from `Drop`.
    pub fn shutdown(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.transport = None;
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.shutdown();
    }
}
