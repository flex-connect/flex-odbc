//! Rust gRPC server SDK for flex-odbc sidecars (ADR 0007, ADR 0008).
//!
//! A sidecar that wants to serve the remote transport accepts TLS channels and
//! answers the unary `Sidecar.Call` RPC with the same `Request` / `Response`
//! envelope the pipe carries. This crate owns the transport concerns so an
//! application only implements [`SessionHandler`] and [`SessionFactory`]:
//!
//! - a TLS-only listener with a bearer token and/or mutual-TLS authentication
//!   checked before dispatch;
//! - one application session per accepted channel, with exactly-once cleanup
//!   on a `free_env` reply, channel close, idle close, or server shutdown;
//! - cancel interception with `HY008` for the cancelled call;
//! - the 64 MiB message bound and a bounded idle-close policy;
//! - stderr-only logging with redacted secrets.
//!
//! Everything is behind the `grpc` feature so a default build compiles no
//! tonic. The application surface is [`ServerConfig`], [`TlsIdentity`],
//! [`AuthToken`], [`SessionHandler`], [`SessionFactory`], [`SessionReply`],
//! [`bind`], [`BoundServer`], and [`serve_blocking`].

#[cfg(feature = "grpc")]
mod config;
#[cfg(feature = "grpc")]
mod server;
#[cfg(feature = "grpc")]
mod service;
#[cfg(feature = "grpc")]
mod session;

#[cfg(feature = "grpc")]
pub use config::{
    AuthToken, DEFAULT_IDLE_TIMEOUT, MAX_MESSAGE_SIZE, ServerConfig, ServerError, TlsIdentity,
};
#[cfg(feature = "grpc")]
pub use server::{BoundServer, bind, serve_blocking};
#[cfg(feature = "grpc")]
pub use session::{SessionFactory, SessionHandler, SessionReply};

#[cfg(all(test, feature = "grpc"))]
mod test_support;
#[cfg(all(test, feature = "grpc"))]
mod tests;
