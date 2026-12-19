//! Replay captured ODBC application traces against flex-odbc.
//!
//! The binary in `main.rs` is a thin wrapper over [`cli::run`]; the modules are
//! exposed so the integration tests can build fixtures and drive the direct
//! replay without a subprocess.

// The backend trait takes ODBC handles as raw pointers and assumes the caller
// passes handles obtained from that backend, exactly as the harness does.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
// The replay dispatcher is a long match-heavy driver; the host library's
// ratchet does not apply to the simulator.
#![allow(clippy::too_many_lines)]

pub mod backend;
pub mod cli;
pub mod direct;
pub mod dm;
pub mod fixture;
pub mod replay;
pub mod report;
pub mod scenarios;
pub mod trace;
