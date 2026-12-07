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
#[cfg(feature = "grpc")]
mod grpc;
mod model;
mod server;
mod transport;
mod view;

#[cfg(test)]
mod test_support;

use std::io;

pub use backend::{Backend, CsvBackend};
pub use controller::RequestRouter;

pub(crate) const PROTOCOL_VERSION: u32 = 1;

/// Run the sidecar selected by the command line: the pipe frame loop by
/// default, or the gRPC server with `--grpc` when the `grpc` feature is built.
pub fn run() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run_with_args(&args)
}

fn run_with_args(args: &[String]) -> io::Result<()> {
    if args.iter().any(|argument| argument == "--grpc") {
        #[cfg(feature = "grpc")]
        {
            return grpc::run(args);
        }
        #[cfg(not(feature = "grpc"))]
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "--grpc requires a build with the `grpc` feature",
            ));
        }
    }
    serve_pipe()
}

/// Serve frames until EOF or `free_env`.
fn serve_pipe() -> io::Result<()> {
    let mut backend =
        CsvBackend::load().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();

    server::serve(&mut backend, &mut input, &mut output)
}
