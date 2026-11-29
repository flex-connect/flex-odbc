//! Inter-process transport abstraction.
//!
//! Only a pipe implementation exists today; a socket transport can be added
//! behind the same [`Transport`] trait when `ipc.mode=socket` is implemented.
//!
//! ## Message dispatch
//!
//! The wire protocol has no message envelope and no correlation ID. The host
//! knows which response type each request produces and the sidecar must answer
//! in order:
//!
//! | Host call | Request | Response |
//! |---|---|---|
//! | `SQLDriverConnect` | `DriverConnectRequest` | `DriverConnectResponse` |
//! | `SQLDisconnect` | `DisconnectRequest` (zero bytes) | `DisconnectResponse` |
//! | future execute/fetch | `ExecuteRequest` / `FetchRequest` | `ExecuteResponse` / `FetchResponse` |
//!
//! Trial-parsing is not a valid dispatch strategy: in proto3 an all-default
//! message such as `DisconnectRequest {}` parses successfully as almost
//! anything.

pub mod frame;
pub mod pipe;

use crate::error::IpcError;

pub trait Transport {
    fn send_frame(&mut self, payload: &[u8]) -> Result<(), IpcError>;
    fn recv_frame(&mut self) -> Result<Vec<u8>, IpcError>;
}
