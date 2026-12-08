//! Inter-process transport abstraction.
//!
//! `transport.type` selects the message channel: `pipe` (the default) or the
//! gRPC remote transport (ADR 0007; `sdk/src/ipc/grpc.rs`, behind the `grpc`
//! feature). `ipc.mode` is the pipe's own setting and is not a transport
//! switch. Security for a network endpoint is part of the gRPC transport
//! (ADR 0008).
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
//! Dropping a half closes that end of the session. A transport also exposes a
//! [`SessionAbort`], the action a missed deadline requires: the pipe kills and
//! reaps the child, which closes the pipe and unblocks the threads, while a
//! remote transport cancels the RPC or trips its cancellation token.
//!
//! The per-request deadline stays enforced by the sidecar's waiter
//! (`ipc.timeout.ms`), not by [`SessionReceiver::recv`]. The pipe cannot
//! interrupt a synchronous read except by closing it, so the deadline is not a
//! `recv` parameter; [`SessionAbort`] is the seam's cancellation token, and the
//! supervisor applies the deadline and calls it.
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
//! deadline is aborted: the pipe kills and reaps the sidecar (ADR 0002), while
//! a remote transport cancels the RPC.
//!
//! Cancellation is capability-negotiated in the handshake: the host sends a
//! `CancelRequest` only when `HelloResponse.supports_cancel` is set, and the
//! cancel frame is written without taking the data round-trip slot.
//!
//! Trial-parsing is not a valid dispatch strategy: in proto3 an all-default
//! message parses successfully as almost anything.

pub mod frame;
#[cfg(feature = "grpc")]
pub mod grpc;
pub mod pipe;

use flex_odbc_proto::{Request, Response};

use crate::error::IpcError;

/// Version carried in every `Request`/`Response` envelope.
pub const PROTOCOL_VERSION: u32 = 1;

/// A bidirectional, message-level session over one sidecar connection.
///
/// The pipe frames each message with the private `ipc::frame` codec; the gRPC
/// transport carries the same `Request`/`Response` envelope over unary
/// `Sidecar.Call` without the frame prefix (ADR 0007).
pub trait SessionTransport: Send + 'static {
    /// Split into independently owned send and receive halves plus the abort
    /// action, so the sidecar's writer and reader threads never share a lock.
    fn into_split(self: Box<Self>) -> SessionParts;
}

/// The owned halves and abort action produced by splitting a session.
pub struct SessionParts {
    pub sender: Box<dyn SessionSender>,
    pub receiver: Box<dyn SessionReceiver>,
    pub abort: Box<dyn SessionAbort>,
}

/// The send half of a session.
pub trait SessionSender: Send + 'static {
    fn send(&mut self, request: &Request) -> Result<(), IpcError>;
}

/// The receive half of a session.
pub trait SessionReceiver: Send + 'static {
    fn recv(&mut self) -> Result<Response, IpcError>;
}

/// The transport's response to a missed deadline.
///
/// It MUST unblock an in-progress [`SessionReceiver::recv`], so a caller waiting
/// on a response fails instead of hanging. The pipe kills and reaps the child,
/// which closes the pipe; a remote transport cancels the RPC or trips its
/// cancellation token. Idempotent and safe to call concurrently.
pub trait SessionAbort: Send + Sync + 'static {
    /// The per-request action: cancel the work a deadline abandoned, leaving
    /// the session usable where the transport allows it.
    fn abort(&self);

    /// The terminal action: stop the transport for good and wake a blocked
    /// [`SessionReceiver::recv`] with `IpcError::Closed`, so the reader thread
    /// exits and `join` completes.
    ///
    /// The default kills the transport, which is what the pipe's `abort` does.
    fn close(&self) {
        self.abort();
    }
}
