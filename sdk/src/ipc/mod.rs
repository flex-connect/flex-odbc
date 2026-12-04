//! Inter-process transport abstraction.
//!
//! Only a pipe implementation exists today; a socket transport can be added
//! behind the same [`Transport`] trait when `ipc.mode=socket` is implemented.
//!
//! ## Message dispatch
//!
//! Version 1 of the wire protocol wraps every operation in a
//! [`flex_odbc_proto::Request`] / [`flex_odbc_proto::Response`] envelope with a
//! protocol version, a request id, and a `oneof` body. See
//! `docs/adr/0001-sidecar-per-environment.md`.
//!
//! | Host call | Request body | Response body |
//! |---|---|---|
//! | spawn | `HelloRequest` | `HelloResponse` |
//! | `SQLAllocEnv` | `AllocEnvRequest` | `OperationResponse` |
//! | `SQLSetEnvAttr` | `SetEnvAttrRequest` | `OperationResponse` |
//! | `SQLAllocConnect` | `AllocConnectRequest` | `OperationResponse` (with `connection_id`) |
//! | `SQLConnect` / `SQLDriverConnect` | `ConnectRequest` | `OperationResponse` |
//! | `SQLDisconnect` | `DisconnectRequest` | `OperationResponse` |
//! | `SQLFreeConnect` | `FreeConnectRequest` | `OperationResponse` |
//! | `SQLExecDirect` | `ExecDirectRequest` | `OperationResponse` (with `result` and `page`) |
//! | `SQLFetch` | `FetchRequest` | `OperationResponse` (with `page`) |
//! | `SQLFreeHandle(STMT)` / `SQLFreeStmt(SQL_DROP)` | `FreeStmtRequest` | `OperationResponse` |
//! | `SQLFreeEnv` | `FreeEnvRequest` | `OperationResponse` |
//! | `SQLCancel` / `SQLCancelHandle` | `CancelRequest` | `CancelResponse` |
//!
//! Dispatch is by `request_id`: a sidecar reader thread routes each response to
//! the waiter registered for that id. One data request is outstanding per
//! environment at a time, and a request that misses its `ipc.timeout.ms`
//! deadline kills the sidecar (ADR 0002).
//!
//! Cancellation is capability-negotiated in the handshake: the host sends a
//! `CancelRequest` only when `HelloResponse.supports_cancel` is set, and the
//! cancel frame is written without taking the data round-trip slot.
//!
//! Trial-parsing is not a valid dispatch strategy: in proto3 an all-default
//! message parses successfully as almost anything.

pub mod frame;
pub mod pipe;

use crate::error::IpcError;

/// Version carried in every `Request`/`Response` envelope.
pub const PROTOCOL_VERSION: u32 = 1;

pub trait Transport {
    fn send_frame(&mut self, payload: &[u8]) -> Result<(), IpcError>;
    fn recv_frame(&mut self) -> Result<Vec<u8>, IpcError>;
}
