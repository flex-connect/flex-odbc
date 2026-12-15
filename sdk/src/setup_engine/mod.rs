//! Setup engine: the declarative property schema, the DSN/connection-string
//! grammar shared by `ConfigDSN` and `SQLDriverConnect` prompting, the ODBC.INI
//! registry layer the setup dialog writes through, and the shared setup engine
//! (mode matrix, completion, host validation, provider retry, and a headless
//! scripted dialog).
//!
//! It also spawns the optional out-of-process setup provider. This module does
//! not spawn a sidecar or cross the FFI boundary. The registry layer and the
//! engine that uses it are Windows-only.

#[cfg(windows)]
pub mod dialog;
pub mod dsn;
#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod enumerate;
pub mod provider;
#[cfg(windows)]
pub mod registry;
pub mod schema;
pub mod scheme;
