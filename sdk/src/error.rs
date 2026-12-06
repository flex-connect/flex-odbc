//! Typed errors for the host.
//!
//! Nothing here crosses the C ABI: an error is converted to an `SQLRETURN` plus a
//! diagnostic record at the ODBC boundary.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not find driver.properties; searched: {searched:?}")]
    NotFound { searched: Vec<PathBuf> },

    #[error("could not read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("missing required property '{0}'")]
    MissingProperty(&'static str),

    #[error(
        "missing required configuration value '{property}'; checked registry key {registry} and files {files:?}"
    )]
    MissingPropertyFromSources {
        property: &'static str,
        registry: String,
        files: Vec<PathBuf>,
    },

    #[error(
        "invalid ipc.timeout.ms value '{0}': expected a non-negative integer of milliseconds, where 0 disables the deadline"
    )]
    InvalidIpcTimeout(String),

    #[error("could not open registry key {key}: Windows error {code}")]
    RegistryOpen { key: String, code: u32 },

    #[error("could not enumerate registry key {key}: Windows error {code}")]
    RegistryEnum { key: String, code: u32 },

    #[error("could not read registry value '{value}' from {key}: Windows error {code}")]
    RegistryRead {
        key: String,
        value: &'static str,
        code: u32,
    },

    #[error("registry value '{value}' in {key} is not a string (type {kind})")]
    RegistryType {
        key: String,
        value: &'static str,
        kind: u32,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("could not parse the sidecar command line: {0}")]
    CommandLine(String),

    #[error("sidecar program not found; tried: {tried:?}")]
    ProgramNotFound { tried: Vec<PathBuf> },

    #[error("command program must be an absolute path: {program}")]
    ProgramNotAbsolute { program: String },

    #[error("could not keep the sidecar alive with the host: {0}")]
    JobObject(String),
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("frame of {0} bytes exceeds the maximum allowed size")]
    TooLarge(usize),

    #[error("the peer sent an empty frame")]
    Empty,

    #[error("peer closed the pipe")]
    Closed,

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error(transparent)]
    Frame(#[from] FrameError),

    #[error("protobuf decode failed: {0}")]
    Decode(#[from] prost::DecodeError),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("the sidecar transport is closed")]
    Closed,

    #[error("the sidecar did not respond within {deadline_ms} ms")]
    Timeout { deadline_ms: u64 },
}

#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    #[error("failed to spawn the sidecar: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("the sidecar did not expose stdin/stdout pipes")]
    MissingStdio,
}

#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error("invalid string length: {0}")]
    InvalidLength(i32),

    #[error("string exceeds the maximum allowed length")]
    StringTooLong,
}
