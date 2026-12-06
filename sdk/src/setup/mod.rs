//! Setup engine: the declarative property schema, the DSN/connection-string
//! grammar shared by `ConfigDSN` and `SQLDriverConnect` prompting, and the
//! ODBC.INI registry layer the setup dialog writes through.
//!
//! This module does not spawn a sidecar or cross the FFI boundary. The
//! registry layer is Windows-only.

pub mod dsn;
#[cfg(windows)]
pub mod registry;
pub mod schema;
