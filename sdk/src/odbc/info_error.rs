//! Information-type failure type shared by `SQLGetInfo` and handle callers.

use flex_odbc_proto::Diagnostic;

use crate::error::IpcError;

/// A failure resolving an information type.
#[derive(Debug)]
pub enum InfoError {
    /// The driver does not implement this InfoType (`HYC00`).
    Unsupported,
    /// The InfoType is in an ODBC-reserved range that ODBC 3.5 does not define
    /// (`HY096`).
    Reserved,
    /// The connection's environment is unavailable (`08S01`).
    NoEnvironment,
    /// The sidecar answered with a failure record.
    Sidecar {
        state: String,
        message: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The sidecar's reply did not carry the value shape the InfoType needs
    /// (`HY000`).
    Malformed,
    /// The transport failed (`08S01`); whether the environment shuts down
    /// depends on the transport's own session fate.
    Transport(IpcError),
}
