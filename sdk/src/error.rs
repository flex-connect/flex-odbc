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

    #[error("unsupported transport.type '{0}': expected 'pipe' or 'grpc'")]
    InvalidTransportType(String),

    #[error("property '{property}' is not applicable to the selected transport (value '{value}')")]
    InapplicableTransportProperty {
        property: &'static str,
        value: String,
    },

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

impl ConfigError {
    /// The SQLSTATE the connect entrypoints post when configuration discovery
    /// failed. `IM002` means no usable data source/configuration was found;
    /// `IM001` means it was found but cannot be used.
    ///
    /// The match is exhaustive so a new variant must be classified explicitly.
    pub fn sql_state(&self) -> &'static str {
        match self {
            ConfigError::NotFound { .. } => "IM002",
            ConfigError::Io { source, .. } => {
                if source.kind() == std::io::ErrorKind::NotFound {
                    "IM002"
                } else {
                    "IM001"
                }
            }
            ConfigError::MissingProperty(_)
            | ConfigError::MissingPropertyFromSources { .. }
            | ConfigError::InvalidIpcTimeout(_)
            | ConfigError::InvalidTransportType(_)
            | ConfigError::InapplicableTransportProperty { .. }
            | ConfigError::RegistryOpen { .. }
            | ConfigError::RegistryEnum { .. }
            | ConfigError::RegistryRead { .. }
            | ConfigError::RegistryType { .. } => "IM001",
        }
    }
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

    #[error("the request was aborted")]
    Aborted,

    #[error("the sidecar did not respond within {deadline_ms} ms")]
    Timeout { deadline_ms: u64 },
}

#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    #[error("failed to spawn the sidecar: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("the sidecar did not expose stdin/stdout pipes")]
    MissingStdio,

    #[error("failed to connect to the gRPC sidecar: {0}")]
    Connect(#[source] IpcError),
}

#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error("invalid string length: {0}")]
    InvalidLength(i32),

    #[error("string exceeds the maximum allowed length")]
    StringTooLong,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    fn io_error(kind: ErrorKind) -> ConfigError {
        ConfigError::Io {
            path: PathBuf::from(r"C:\missing\driver.properties"),
            source: Error::from(kind),
        }
    }

    #[test]
    fn not_found_classifies_as_im002() {
        assert_eq!(
            ConfigError::NotFound { searched: vec![] }.sql_state(),
            "IM002"
        );
    }

    #[test]
    fn io_not_found_classifies_as_im002() {
        assert_eq!(io_error(ErrorKind::NotFound).sql_state(), "IM002");
    }

    #[test]
    fn io_other_kind_classifies_as_im001() {
        assert_eq!(io_error(ErrorKind::PermissionDenied).sql_state(), "IM001");
        assert_eq!(io_error(ErrorKind::InvalidData).sql_state(), "IM001");
    }

    #[test]
    fn missing_property_classifies_as_im001() {
        assert_eq!(
            ConfigError::MissingProperty("protocol.type").sql_state(),
            "IM001"
        );
    }

    #[test]
    fn missing_property_from_sources_classifies_as_im001() {
        assert_eq!(
            ConfigError::MissingPropertyFromSources {
                property: "protocol.type",
                registry: r"HKCU\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
                files: vec![],
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn invalid_ipc_timeout_classifies_as_im001() {
        assert_eq!(
            ConfigError::InvalidIpcTimeout("soon".to_owned()).sql_state(),
            "IM001"
        );
    }

    #[test]
    fn invalid_transport_type_classifies_as_im001() {
        assert_eq!(
            ConfigError::InvalidTransportType("socket".to_owned()).sql_state(),
            "IM001"
        );
    }

    #[test]
    fn inapplicable_transport_property_classifies_as_im001() {
        assert_eq!(
            ConfigError::InapplicableTransportProperty {
                property: "transport.endpoint",
                value: "https://host:443".to_owned(),
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn registry_open_classifies_as_im001() {
        assert_eq!(
            ConfigError::RegistryOpen {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
                code: 5,
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn registry_enum_classifies_as_im001() {
        assert_eq!(
            ConfigError::RegistryEnum {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI".to_owned(),
                code: 5,
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn registry_read_classifies_as_im001() {
        assert_eq!(
            ConfigError::RegistryRead {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
                value: "SidecarCommand",
                code: 5,
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn registry_type_classifies_as_im001() {
        assert_eq!(
            ConfigError::RegistryType {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
                value: "SidecarCommand",
                kind: 4,
            }
            .sql_state(),
            "IM001"
        );
    }
}
