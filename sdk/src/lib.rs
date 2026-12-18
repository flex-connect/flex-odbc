//! flex-odbc: the ODBC driver host.
//!
//! `flex_odbc.dll` is a thin ODBC driver that hands the real work to a
//! per-environment "sidecar" over a TLS gRPC channel carrying the protobuf
//! `Request`/`Response` envelope.
//!
//! Layers:
//! - [`odbc`]: C types, constants, the exported entrypoints, handles, diagnostics
//! - [`sidecar`] + [`ipc`]: the gRPC connection, request/response, supervision
//! - [`config`]: the `ODBCINST.INI` driver key and its values
//! - [`platform`]: Windows-specific helpers (module path, command-line splitting)

#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
// Unit tests call the exported ABI directly. Production code documents every
// unsafe block; test-only calls are short-lived and audited as test code.
#![cfg_attr(test, allow(clippy::undocumented_unsafe_blocks))]

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "flex-odbc supports 64-bit targets only: 32-bit `extern \"system\"` symbols \
     are decorated and would need explicit export aliases"
);

pub mod config;
pub mod connstr;
pub mod error;
pub mod ipc;
pub(crate) mod launcher;
pub(crate) mod oauth;
pub mod odbc;
pub mod platform;
pub mod secret;
pub(crate) mod session;
pub mod setup_engine;
pub mod sidecar;
#[cfg(test)]
pub(crate) mod test_certs;
pub mod transport;
