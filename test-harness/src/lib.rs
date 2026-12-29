//! Reusable conformance harness for flex-odbc sidecar implementations.
//!
//! The harness drives the SDK — either the linked library or a built
//! `flex_odbc.dll` — through the connection lifecycle against a sidecar command
//! line. It is usable as a library by the repository's tests and as the
//! `flex-odbc-test-harness` binary by anyone implementing a sidecar.
//!
//! Test binaries contain many tests, so the process-global environment
//! variables (`FLEX_ODBC_ODBCINST_ROOT`, `MOCK_SIDECAR_*`) can race across
//! tests in the same process unless the suite runs with `--test-threads=1`
//! (see `DEVELOPMENT.md`).

// The wrappers take ODBC handles as raw pointers and assume the caller passes
// handles obtained from this harness; that contract is what keeps the test code
// free of `unsafe` noise.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
// The harness calls the driver's C ABI through raw function pointers; the
// wrappers document the handle contract once at the type level, and adding a
// SAFETY comment to each of the ~350 call sites is deferred.
#![allow(clippy::undocumented_unsafe_blocks)]
// The replay and conformance drivers are long match-heavy dispatchers; the
// host library's ratchet does not apply to the harness.
#![allow(clippy::too_many_lines)]

pub use flex_odbc_test_support::DllTrustRootsGuard;

use flex_odbc::odbc::convert::types::SQL_C_WCHAR;
use flex_odbc::platform::{decode_ansi, encode_ansi};

mod harness;
pub use harness::*;

pub mod dm;
pub mod function_baseline_replay;
pub mod function_baselines;
pub mod grpc_conformance;
pub mod parameter_baseline_replay;
pub mod parameter_baselines;
pub mod query_baseline_replay;
pub mod query_baselines;
pub mod setup_sql;
pub use flex_odbc::odbc::ffi::*;
pub use flex_odbc::odbc::*;
