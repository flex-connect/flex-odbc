//! flex-odbc: the ODBC driver host.
//!
//! `flex_odbc.dll` is a thin ODBC driver that hands the real work to a
//! per-driver-key-session "sidecar" over a TLS gRPC channel carrying the protobuf
//! `Request`/`Response` envelope.
//!
//! Layers:
//! - [`odbc`]: C types, constants, the exported entrypoints, handles, diagnostics
//! - [`sidecar`] + [`ipc`]: the gRPC connection, request/response, supervision
//! - [`config`]: the `ODBCINST.INI` driver key and its values
//! - [`platform`]: Windows-specific helpers (module path, command-line splitting)

#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![warn(clippy::disallowed_methods)]
// Unit tests call the exported ABI directly. Production code documents every
// unsafe block; test-only calls are short-lived and audited as test code.
#![cfg_attr(test, allow(clippy::undocumented_unsafe_blocks))]

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "flex-odbc supports 64-bit targets only: 32-bit `extern \"system\"` symbols \
     are decorated and would need explicit export aliases"
);

pub mod api;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod auth_error;

#[cfg(feature = "sdk-internals")]
pub mod config;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod config;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod connstr;
#[cfg(feature = "sdk-internals")]
pub mod error;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod error;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod http_policy;
#[cfg(feature = "sdk-internals")]
pub mod ipc;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod ipc;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod launcher;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod oauth;
#[cfg(feature = "sdk-internals")]
pub mod odbc;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod odbc;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod odbc_info;
#[cfg(feature = "sdk-internals")]
pub mod odbc_types;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod odbc_types;
#[cfg(feature = "sdk-internals")]
pub mod platform;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod platform;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod redact;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod secret;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod session;
#[cfg(feature = "sdk-internals")]
pub mod setup_engine;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod setup_engine;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod sidecar;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod sql_dialect;
pub(crate) mod sync;
#[cfg(test)]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod test_certs;
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod token_cache;
pub(crate) mod trace;
#[cfg(feature = "sdk-internals")]
pub mod transport;
#[cfg(not(feature = "sdk-internals"))]
#[cfg_attr(
    not(feature = "sdk-internals"),
    allow(unreachable_pub, unused_imports, dead_code)
)]
pub(crate) mod transport;
