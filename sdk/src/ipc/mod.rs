//! Inter-process transport abstraction.
//!
//! `ipc.mode` selects the pipe transport only. A socket or gRPC transport is
//! not an `ipc.mode`: it needs its own ADR and security model (ADR 0002 §7).
//!
//! ## The session seam
//!
//! [`SessionTransport`] is a bidirectional, message-level session over one
//! sidecar connection. It sends and receives the
//! [`flex_odbc_proto::Request`] / [`flex_odbc_proto::Response`] envelope and
//! splits into independently owned send and receive halves, so the sidecar's
//! writer and reader threads never share a lock. For the pipe, `ipc::frame` is
//! a private codec: the framing bytes never cross this seam.
//!
//! Dropping a half closes that end of the session. Aborting the process stays
//! the supervisor's action: `Sidecar::terminate` kills the child, which closes
//! the pipe and unblocks the threads. Per-message deadlines and a session
//! supervisor are separate, dependent slices.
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

use flex_odbc_proto::{Request, Response};

use crate::error::IpcError;

/// Version carried in every `Request`/`Response` envelope.
pub const PROTOCOL_VERSION: u32 = 1;

/// A bidirectional, message-level session over one sidecar connection.
///
/// The pipe implementation frames each message with `ipc::frame`; that codec
/// is private to the pipe. A future transport may encode differently.
pub trait SessionTransport: Send + 'static {
    /// Split into independently owned send and receive halves so the sidecar's
    /// writer and reader threads never share a lock.
    fn into_split(self: Box<Self>) -> (Box<dyn SessionSender>, Box<dyn SessionReceiver>);
}

/// The send half of a session.
pub trait SessionSender: Send + 'static {
    fn send(&mut self, request: &Request) -> Result<(), IpcError>;
}

/// The receive half of a session.
pub trait SessionReceiver: Send + 'static {
    fn recv(&mut self) -> Result<Response, IpcError>;
}
