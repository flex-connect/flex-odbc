//! Example flex-odbc sidecar backed by the fixture CSV files.
//!
//! The host connects to one of these per ODBC environment over TLS gRPC and
//! exchanges the `Request`/`Response` protobuf envelope. Diagnostics go to
//! stderr; stdout carries nothing.
//!
//! The sidecar loads `customers.csv` and `orders.csv` from the directory named
//! by `FLEX_ODBC_SAMPLE_DATA` at startup; a missing variable, file, or malformed
//! file is a startup failure. The starter answers the `customer_types` and
//! `longvarchar_200kb` fixture queries and returns `HYC00` for every other
//! statement, catalog call, and forwarded attribute (ADR 0015).
//!
//! The crate follows the shared sample layout: `model` (domain data, no
//! protobuf), `data` (CSV ingestion), `view` (domain-to-protobuf projection and
//! response factories), `backend` (the capability implementations and router
//! wiring), `grpc` (the server entry point), and `router_tests` (the routing
//! tests). `run` is the entry point used by the binary.

// The sample's internal modules are private; their `pub` items are crate-local
// helpers, not a published API. The sample is an example sidecar, so it keeps
// the shared sample layout rather than narrowing every helper to `pub(crate)`.
#![allow(unreachable_pub)]

mod backend;
mod data;
mod grpc;
mod model;
mod view;

#[cfg(test)]
mod router_tests;
#[cfg(test)]
mod test_support;

use std::io;

pub use backend::{CUSTOMER_TYPES_SQL, CsvBackend, LONGVARCHAR_200KB_SQL, router};
pub use model::{CancelCheck, CancelFlag};

#[allow(dead_code)]
pub(crate) const PROTOCOL_VERSION: u32 = 1;

/// Run the gRPC sidecar server.
pub fn run() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    grpc::run(&args)
}
