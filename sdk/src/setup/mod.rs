//! Setup engine: the declarative property schema and the DSN/connection-string
//! grammar shared by `ConfigDSN` and `SQLDriverConnect` prompting.
//!
//! This module is pure host code: it does not touch the registry, spawn a
//! sidecar, or cross the FFI boundary.

pub mod dsn;
pub mod schema;
