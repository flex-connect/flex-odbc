//! Inter-process transport abstraction.
//!
//! The message channel is the gRPC remote transport over TLS (ADR 0007,
//! ADR 0008; `sdk/src/ipc/grpc.rs`).
//!
//! ## The session seam
//!
//! [`SessionTransport`] is a bidirectional, message-level session over one
//! sidecar connection. It sends and receives the
//! [`flex_odbc_proto::Request`] / [`flex_odbc_proto::Response`] envelope and
//! splits into independently owned send and receive halves, so the sidecar's
//! writer and reader threads never share a lock.
//!
//! Dropping a half closes that end of the session. A transport also exposes a
//! [`SessionAbort`], the action a missed deadline requires: cancel the RPC or
//! trip the transport's cancellation token.
//!
//! The per-request deadline is applied by the sidecar's waiter, not by
//! [`SessionReceiver::recv`]: [`SessionAbort`] is the seam's cancellation
//! token, and the sidecar applies the deadline and calls it.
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
//! environment at a time, and a request that misses its deadline cancels the
//! in-flight RPC (ADR 0007 §3).
//!
//! Cancellation is capability-negotiated in the handshake: the host sends a
//! `CancelRequest` only when `HelloResponse.supports_cancel` is set, and the
//! cancel frame is written without taking the data round-trip slot.
//!
//! Trial-parsing is not a valid dispatch strategy: in proto3 an all-default
//! message parses successfully as almost anything.

pub mod grpc;
#[cfg(any(test, feature = "test-trust-roots"))]
pub mod trust_roots;

use std::time::Instant;

use flex_odbc_proto::{Request, Response};

use crate::error::IpcError;

/// Version carried in every `Request`/`Response` envelope.
pub const PROTOCOL_VERSION: u32 = 1;

/// A bidirectional, message-level session over one sidecar connection.
///
/// The gRPC transport carries the `Request`/`Response` envelope over unary
/// `Sidecar.Call` (ADR 0007 decision 2).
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
    /// Send one request. The caller measures the encoded length once and
    /// passes it as `encoded_len`; the transport checks that length against
    /// its message bound. The absolute `deadline` travels with the request so
    /// the transport can attach the `grpc-timeout` metadata; `None` waits
    /// without a deadline.
    fn send(
        &mut self,
        request: Request,
        encoded_len: usize,
        deadline: Option<Instant>,
    ) -> Result<(), IpcError>;
}

/// The receive half of a session.
pub trait SessionReceiver: Send + 'static {
    fn recv(&mut self) -> Result<Response, IpcError>;
}

/// The transport's response to a missed deadline.
///
/// It MUST unblock an in-progress [`SessionReceiver::recv`], so a caller waiting
/// on a response fails instead of hanging. The transport cancels the RPC or
/// trips its cancellation token. Idempotent and safe to call concurrently.
pub trait SessionAbort: Send + Sync + 'static {
    /// The per-request action: cancel the work a deadline abandoned, leaving
    /// the session usable where the transport allows it.
    fn abort(&self);

    /// The terminal action: stop the transport for good and wake a blocked
    /// [`SessionReceiver::recv`] with `IpcError::Closed`, so the reader thread
    /// exits and `join` completes.
    ///
    /// The default uses the per-request action.
    fn close(&self) {
        self.abort();
    }
}
