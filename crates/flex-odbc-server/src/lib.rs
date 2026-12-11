//! Rust gRPC server SDK for flex-odbc sidecars (ADR 0007, ADR 0008).
//!
//! A sidecar that wants to serve the remote transport accepts TLS channels and
//! answers the unary `Sidecar.Call` RPC with the same `Request` / `Response`
//! envelope the pipe carries. This crate owns the transport concerns so an
//! application only implements [`SessionHandler`] and [`SessionFactory`]:
//!
//! - a TLS-only listener with a bearer token and/or mutual-TLS authentication
//!   checked before dispatch;
//! - an authorization decision point over the authenticated listener identity
//!   and the governed request, with a stderr audit line per decision;
//! - one application session per accepted channel, with exactly-once cleanup
//!   on a `free_env` reply, channel close, idle close, or server shutdown;
//! - cancel interception with `HY008` for the cancelled call;
//! - the 64 MiB message bound and a bounded idle-close policy;
//! - stderr-only logging with redacted secrets.
//!
//! The application surface is [`ServerConfig`], [`TlsIdentity`], [`AuthToken`],
//! [`AuthorizationPolicy`], [`RequestContext`], [`Decision`], [`AuthMethod`],
//! [`SessionHandler`], [`SessionFactory`], [`SessionReply`], [`bind`],
//! [`BoundServer`], and [`serve_blocking`].

mod authorization;
mod config;
mod server;
mod service;
mod session;

pub use authorization::{AuthMethod, AuthorizationPolicy, Decision, RequestContext};
pub use config::{
    AuthToken, DEFAULT_IDLE_TIMEOUT, MAX_MESSAGE_SIZE, ServerConfig, ServerError, TlsIdentity,
};
pub use server::{BoundServer, bind, serve_blocking};
pub use session::{SessionFactory, SessionHandler, SessionReply};

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
