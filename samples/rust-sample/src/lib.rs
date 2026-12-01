//! Example flex-odbc sidecar backed by the fixture CSV files.
//!
//! The host spawns one of these per ODBC environment and speaks
//! `[u32 little-endian length][Request/Response protobuf]` frames over
//! stdin/stdout. stdout carries frames only; diagnostics go to stderr.
//!
//! The sidecar loads `customers.csv` and `orders.csv` from the directory named
//! by `FLEX_ODBC_SAMPLE_DATA` at startup; a missing variable, file, or malformed
//! file is a startup failure. A small normalized-SQL dispatch answers the
//! fixture queries used by the function replay and the harness query tier.
//!
//! The crate follows the shared sample layout: `model` (domain data, no
//! protobuf), `data` (CSV ingestion), `view` (domain-to-protobuf projection and
//! response factories), `backend` (the implementer surface), `controller`
//! (request routing and handlers), `transport` (framing), and `server` (the
//! read/route/write loop). `run` is the entry point used by the binary.

mod backend;
mod controller;
mod data;
mod model;
mod server;
mod transport;
mod view;

#[cfg(test)]
mod test_support;

use std::io;

pub use backend::{Backend, CsvBackend};

pub(crate) const PROTOCOL_VERSION: u32 = 1;

/// Load the backend and serve frames until EOF or `free_env`.
pub fn run() -> io::Result<()> {
    let mut backend =
        CsvBackend::load().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    eprintln!("rust-sidecar: ready, waiting for frames");

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();

    server::serve(&mut backend, &mut input, &mut output)
}
