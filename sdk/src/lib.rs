//! flex-odbc: the ODBC driver host.
//!
//! `flex_odbc.dll` is a thin ODBC driver that hands the real work to a
//! per-environment "sidecar" process over length-prefixed protobuf frames on the
//! child's stdin/stdout pipes.
//!
//! Layers:
//! - [`odbc`]: C types, constants, the exported entrypoints, handles, diagnostics
//! - [`sidecar`] + [`ipc`]: process spawn, framing, request/response
//! - [`config`]: the `ODBCINST.INI` driver key and its values
//! - [`platform`]: Windows-specific helpers (module path, command-line splitting)

#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "flex-odbc supports 64-bit targets only: 32-bit `extern \"system\"` symbols \
     are decorated and would need explicit export aliases"
);

pub mod config;
pub mod error;
pub mod ipc;
pub(crate) mod oauth;
pub mod odbc;
pub mod platform;
pub mod secret;
pub(crate) mod session;
pub mod setup;
pub mod sidecar;
pub(crate) mod supervisor;
#[cfg(all(test, feature = "grpc"))]
pub(crate) mod test_certs;
pub mod transport;
