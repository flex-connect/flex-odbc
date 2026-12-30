//! Rust gRPC server SDK for flex-odbc sidecars (ADR 0007, ADR 0008).
//!
//! A sidecar that wants to serve the remote transport accepts TLS channels and
//! answers the unary `Sidecar.Call` RPC with the same `Request` / `Response`
//! envelope the pipe carries. This crate owns the transport concerns so an
//! application serves a backend through the typed [`Router`] (assembled with
//! [`RouterBuilder`] and [`Capabilities`] from backends implementing the
//! capability traits) or implements [`SessionHandler`] and [`SessionFactory`]
//! directly:
//!
//! - a TLS-only listener with a bearer token and/or mutual-TLS authentication
//!   checked before dispatch;
//! - an authorization decision point over the authenticated listener identity
//!   and the governed request, with a stderr audit line per decision;
//! - one application session per accepted channel, with exactly-once cleanup
//!   on a `free_env` reply, channel close, idle close, or server shutdown;
//! - cancel interception with `HY008` for the cancelled call, plus a per-call
//!   [`CancelToken`] a handler can observe to stop its own work early;
//! - the 64 MiB message bound and a bounded idle-close policy;
//! - stderr-only logging with redacted secrets.
//!
//! The application surface is [`ServerConfig`], [`TlsIdentity`], [`AuthToken`],
//! [`AuthorizationPolicy`], [`RequestContext`], [`Decision`], [`AuthMethod`],
//! [`Router`], [`RouterBuilder`], [`Capabilities`], [`RouterError`],
//! [`RouterSessionFactory`], [`Shared`], the capability traits
//! ([`EnvironmentBackend`], [`ConnectionBackend`], [`StatementBackend`],
//! [`CatalogBackend`], [`AttributeBackend`], [`InfoBackend`],
//! [`SetPosBackend`], [`AuthRefreshBackend`], [`EnumerationBackend`],
//! [`AuthConfigBackend`], [`TypeInfoBackend`], [`EndTranBackend`]),
//! [`SessionHandler`], [`SessionFactory`], [`SessionReply`], [`CancelToken`],
//! [`bind`], [`BoundServer`], and [`serve_blocking`].
//!
//! A handler receives the call's [`CancelToken`] and can stop scanning when it
//! is tripped. A handler that cannot interrupt ignores the token: the
//! transport still answers a cancelled call with `HY008` and discards the late
//! reply.

// Cargo rejects combining `[lints] workspace = true` with local
// `[lints.rust]`/`[lints.clippy]` tables, so the server-only lints are
// crate-level attributes.
#![warn(missing_docs)]
#![warn(clippy::fn_params_excessive_bools)]
#![warn(clippy::wildcard_enum_match_arm)]

mod authorization;
mod capability;
mod config;
mod launch_material;
mod router;
mod server;
mod service;
mod session;

pub use authorization::{AuthMethod, AuthorizationPolicy, Decision, RequestContext};
pub use capability::{
    AttributeBackend, AuthConfigBackend, AuthRefreshBackend, BulkBackend, CatalogBackend,
    ConnectionBackend, EndTranBackend, EnumerationBackend, EnvironmentBackend, InfoBackend,
    SetPosBackend, StatementBackend, TypeInfoBackend,
};
pub use config::{
    AuthToken, DEFAULT_CALL_TIMEOUT, DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
    DEFAULT_CONNECTED_IDLE_TIMEOUT, DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
    DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, DEFAULT_IDLE_TIMEOUT, DEFAULT_MAX_CONCURRENT_STREAMS,
    DEFAULT_MAX_CONNECTIONS, DEFAULT_TCP_KEEPALIVE, MAX_DECODING_MESSAGE_SIZE, MAX_MESSAGE_SIZE,
    ServerConfig, ServerError, TlsIdentity,
};
pub use flex_odbc_proto::Operation;
pub use launch_material::LaunchMaterial;
pub use router::{Capabilities, Router, RouterBuilder, RouterError, RouterSessionFactory, Shared};
pub use server::{BoundServer, bind, serve_blocking};
pub use session::{CancelToken, SessionFactory, SessionHandler, SessionReply};

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
