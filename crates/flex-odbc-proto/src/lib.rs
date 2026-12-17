//! Generated protobuf types for the flex-odbc sidecar protocol.
//!
//! The contract is the flat set of `proto/*.proto` files in the repository root.
//! `driver.proto` is the versioned envelope; the other files hold domain
//! messages. All files share package `dev.flexconnect.odbc`, so prost generates
//! a single module.

// The generated envelope's largest oneof variant is the auth-config reply; its
// size is a wire-shape choice, not a Rust-side layout defect.
#![allow(clippy::large_enum_variant)]

include!(concat!(env!("OUT_DIR"), "/dev.flexconnect.odbc.rs"));

/// The page size a sidecar uses when a page-carrying request leaves
/// `max_rows = 0`.
pub const PROTOCOL_DEFAULT_MAX_ROWS: u32 = 500;

/// The largest `max_rows` a sidecar honors; a larger request value is clamped,
/// not an error.
pub const PROTOCOL_MAX_ROWS: u32 = 10_000;

/// The default `max_bytes`: zero means no byte limit.
pub const PROTOCOL_DEFAULT_MAX_BYTES: u32 = 0;

/// The unary gRPC service binding for the same envelope (ADR 0007 section 2).
///
/// Generated from `proto/service.proto` into its own `OUT_DIR` subdirectory.
/// The stubs reference the message types in this crate through `extern_path`;
/// no envelope or domain message is duplicated.
pub mod grpc {
    include!(concat!(env!("OUT_DIR"), "/grpc/dev.flexconnect.odbc.rs"));
}

/// Re-export of the gRPC runtime so callers can name generated request,
/// response, and stream types without adding a second dependency.
pub use tonic;
