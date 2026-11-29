//! flex-odbc: the ODBC driver host.
//!
//! `flex_odbc.dll` is a thin ODBC driver that hands the real work to a
//! per-connection "sidecar" process over length-prefixed protobuf frames on the
//! child's stdin/stdout pipes.
//!
//! Layers:
//! - [`odbc`]: C types, constants, the exported entrypoints, handles, diagnostics
//! - [`sidecar`] + [`ipc`]: process spawn, framing, request/response
//! - [`config`]: `driver.properties` discovery and parsing
//! - [`platform`]: Windows-specific helpers (module path, command-line splitting)

#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "flex-odbc currently supports 64-bit targets only: 32-bit `extern \"system\"` \
     symbols are decorated and would need aliases in flex_odbc.def"
);

pub mod config;
pub mod error;
pub mod ipc;
pub mod odbc;
pub mod platform;
pub mod sidecar;
