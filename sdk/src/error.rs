//! Typed errors for the host.
//!
//! Nothing here crosses the C ABI: an error is converted to an `SQLRETURN` plus a
//! diagnostic record at the ODBC boundary.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

#[derive(thiserror::Error)]
pub enum ConfigError {
    #[error("could not find a usable driver configuration at registry key {key}")]
    NotFound { key: String },

    #[error("missing required configuration value '{property}' in registry key {key}")]
    MissingRegistryValue { property: &'static str, key: String },

    #[error("missing required property '{0}'")]
    MissingProperty(&'static str),

    #[error("Unsupported protocol.type '{0}': only 'protobuf' is implemented")]
    UnsupportedProtocol(String),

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

    #[error("invalid transport.endpoint '{value}': {reason}")]
    InvalidEndpoint { value: String, reason: &'static str },

    #[error("invalid TransportIdleTimeoutMs '{value}': expected decimal milliseconds")]
    InvalidIdleTimeout { value: String },

    #[error("invalid TransportMaxCallMs '{value}': expected decimal milliseconds")]
    InvalidMaxCall { value: String },

    #[error("invalid SqlDialect '{value}': expected tsql, postgres, or ansi")]
    InvalidSqlDialect { value: String },

    #[error("invalid SidecarLaunchExecutable path '{value}': {reason}")]
    InvalidLaunchPath { value: String, reason: &'static str },

    #[error("invalid {property} '{value}': expected decimal milliseconds")]
    InvalidLaunchTimeout {
        property: &'static str,
        value: String,
    },

    #[error("invalid SidecarLaunchArgs: {reason}")]
    InvalidLaunchArgs { value: String, reason: &'static str },

    #[error("invalid {property} '{value}': expected 64 hexadecimal characters")]
    InvalidLaunchSha256 {
        property: &'static str,
        value: String,
    },

    #[error("could not choose a loopback port for the launched sidecar: {reason}")]
    LaunchPortUnavailable { reason: String },

    #[error("TransportTlsCert and TransportTlsKey must be set together")]
    IncompleteTlsIdentity,

    #[error("invalid TransportTlsServerName '{value}'")]
    InvalidServerName { value: String },

    #[error("the endpoint {endpoint} requires a client certificate or a TransportTokenFile token")]
    CredentialRequired { endpoint: String },

    #[error("could not prepare the launch material: {reason}")]
    LaunchMaterial { reason: String },

    #[error("could not start the launch stderr capture: {reason}")]
    StderrCapture { reason: String },

    #[error("could not read {path}: {source}")]
    UnreadableMaterial {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{path} is empty")]
    EmptyMaterialFile { path: PathBuf },

    #[error("the token file {path} is empty")]
    EmptyTokenFile { path: PathBuf },

    #[error("property '{property}' is not a legal gRPC metadata value")]
    InvalidTokenValue { property: &'static str },

    #[error("{path} is not valid PEM material")]
    InvalidTlsMaterial { path: PathBuf },

    #[error("the certificate {cert} and private key {key} do not form a pair")]
    TlsIdentityMismatch { cert: PathBuf, key: PathBuf },

    #[error("could not resolve the endpoint host '{host}'")]
    EndpointResolution { host: String },

    #[error("could not load the system trust store")]
    SystemTrustRoots,
}

fn debug_value(f: &mut fmt::Formatter<'_>, name: &str, value: &dyn fmt::Debug) -> fmt::Result {
    f.debug_struct(name).field("value", value).finish()
}

impl fmt::Debug for ConfigError {
    /// Debug never renders the untrusted launch values; `Display` renders the
    /// launch path because a path is not a secret.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { key } => f.debug_struct("NotFound").field("key", key).finish(),
            Self::MissingRegistryValue { property, key } => f
                .debug_struct("MissingRegistryValue")
                .field("property", property)
                .field("key", key)
                .finish(),
            Self::MissingProperty(property) => {
                f.debug_tuple("MissingProperty").field(property).finish()
            }
            Self::UnsupportedProtocol(protocol) => f
                .debug_tuple("UnsupportedProtocol")
                .field(protocol)
                .finish(),
            Self::RegistryOpen { key, code } => f
                .debug_struct("RegistryOpen")
                .field("key", key)
                .field("code", code)
                .finish(),
            Self::RegistryEnum { key, code } => f
                .debug_struct("RegistryEnum")
                .field("key", key)
                .field("code", code)
                .finish(),
            Self::RegistryRead { key, value, code } => f
                .debug_struct("RegistryRead")
                .field("key", key)
                .field("value", value)
                .field("code", code)
                .finish(),
            Self::RegistryType { key, value, kind } => f
                .debug_struct("RegistryType")
                .field("key", key)
                .field("value", value)
                .field("kind", kind)
                .finish(),
            Self::InvalidEndpoint { value, reason } => f
                .debug_struct("InvalidEndpoint")
                .field("value", value)
                .field("reason", reason)
                .finish(),
            Self::InvalidIdleTimeout { value } => debug_value(f, "InvalidIdleTimeout", value),
            Self::InvalidMaxCall { value } => debug_value(f, "InvalidMaxCall", value),
            Self::InvalidSqlDialect { value } => {
                f.debug_tuple("InvalidSqlDialect").field(value).finish()
            }
            Self::InvalidLaunchPath { reason, .. } => f
                .debug_struct("InvalidLaunchPath")
                .field("reason", reason)
                .finish(),
            Self::InvalidLaunchTimeout { property, value } => f
                .debug_struct("InvalidLaunchTimeout")
                .field("property", property)
                .field("value", value)
                .finish(),
            Self::InvalidLaunchArgs { reason, .. } => f
                .debug_struct("InvalidLaunchArgs")
                .field("reason", reason)
                .finish(),
            Self::InvalidLaunchSha256 { property, value } => f
                .debug_struct("InvalidLaunchSha256")
                .field("property", property)
                .field("value", value)
                .finish(),
            Self::LaunchPortUnavailable { reason } => f
                .debug_struct("LaunchPortUnavailable")
                .field("reason", reason)
                .finish(),
            Self::IncompleteTlsIdentity => f.write_str("IncompleteTlsIdentity"),
            Self::InvalidServerName { value } => debug_value(f, "InvalidServerName", value),
            Self::CredentialRequired { endpoint } => f
                .debug_struct("CredentialRequired")
                .field("endpoint", endpoint)
                .finish(),
            Self::LaunchMaterial { reason } => f
                .debug_struct("LaunchMaterial")
                .field("reason", reason)
                .finish(),
            Self::StderrCapture { reason } => f
                .debug_struct("StderrCapture")
                .field("reason", reason)
                .finish(),
            Self::UnreadableMaterial { path, source } => f
                .debug_struct("UnreadableMaterial")
                .field("path", path)
                .field("source", source)
                .finish(),
            Self::EmptyMaterialFile { path } => f
                .debug_struct("EmptyMaterialFile")
                .field("path", path)
                .finish(),
            Self::EmptyTokenFile { path } => f
                .debug_struct("EmptyTokenFile")
                .field("path", path)
                .finish(),
            Self::InvalidTokenValue { property } => f
                .debug_struct("InvalidTokenValue")
                .field("property", property)
                .finish(),
            Self::InvalidTlsMaterial { path } => f
                .debug_struct("InvalidTlsMaterial")
                .field("path", path)
                .finish(),
            Self::TlsIdentityMismatch { cert, key } => f
                .debug_struct("TlsIdentityMismatch")
                .field("cert", cert)
                .field("key", key)
                .finish(),
            Self::EndpointResolution { host } => f
                .debug_struct("EndpointResolution")
                .field("host", host)
                .finish(),
            Self::SystemTrustRoots => f.write_str("SystemTrustRoots"),
        }
    }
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
            ConfigError::MissingProperty(_)
            | ConfigError::MissingRegistryValue { .. }
            | ConfigError::UnsupportedProtocol(_)
            | ConfigError::RegistryOpen { .. }
            | ConfigError::RegistryEnum { .. }
            | ConfigError::RegistryRead { .. }
            | ConfigError::RegistryType { .. }
            | ConfigError::InvalidEndpoint { .. }
            | ConfigError::InvalidIdleTimeout { .. }
            | ConfigError::InvalidMaxCall { .. }
            | ConfigError::InvalidSqlDialect { .. }
            | ConfigError::InvalidLaunchPath { .. }
            | ConfigError::InvalidLaunchTimeout { .. }
            | ConfigError::InvalidLaunchArgs { .. }
            | ConfigError::InvalidLaunchSha256 { .. }
            | ConfigError::LaunchPortUnavailable { .. }
            | ConfigError::IncompleteTlsIdentity
            | ConfigError::InvalidServerName { .. }
            | ConfigError::CredentialRequired { .. }
            | ConfigError::LaunchMaterial { .. }
            | ConfigError::StderrCapture { .. }
            | ConfigError::UnreadableMaterial { .. }
            | ConfigError::EmptyMaterialFile { .. }
            | ConfigError::EmptyTokenFile { .. }
            | ConfigError::InvalidTokenValue { .. }
            | ConfigError::InvalidTlsMaterial { .. }
            | ConfigError::TlsIdentityMismatch { .. }
            | ConfigError::EndpointResolution { .. }
            | ConfigError::SystemTrustRoots => "IM001",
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

    #[error("could not start {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("could not open the system browser: {0}")]
    OpenBrowser(String),

    #[error("could not show the device-code prompt: {0}")]
    DevicePrompt(String),

    #[error("could not pin the host module in the process: {0}")]
    ModulePin(String),
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("protobuf decode failed: {0}")]
    Decode(#[from] prost::DecodeError),

    #[error("protocol error: {0}")]
    Protocol(#[source] ProtocolError),

    #[error("the sidecar transport is closed")]
    Closed,

    #[error("the request was aborted")]
    Aborted,

    #[error("the request was cancelled")]
    Cancelled,

    #[error("the sidecar did not respond within {deadline_ms} ms")]
    Timeout { deadline_ms: u64 },

    #[error("the sidecar rejected the client credentials")]
    Unauthenticated,

    #[error("the sidecar reported a server failure ({code}): {message}")]
    Server {
        request_id: u64,
        code: String,
        message: String,
    },

    #[error("the request of {encoded_len} bytes exceeds the {limit}-byte gRPC message bound")]
    OversizeRequest { encoded_len: usize, limit: usize },

    #[error("could not re-establish the sidecar session: {0}")]
    Reestablish(#[source] ReestablishError),
}

/// A protocol violation reported by the transport or the sidecar.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct ProtocolError {
    message: String,
}

impl ProtocolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

/// A failed transparent reopen of the sidecar session.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct ReestablishError {
    message: String,
}

impl ReestablishError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// A sidecar process launch failure.
#[derive(Debug)]
pub enum LaunchError {
    ChildExited {
        exit_code: Option<i32>,
        tail: String,
    },
    PinMismatch,
    NotReady {
        attempts: u32,
        exit_code: Option<i32>,
        tail: String,
    },
    Timeout {
        timeout_ms: u128,
    },
}

fn launch_exit_code(exit_code: Option<i32>) -> String {
    match exit_code {
        Some(code) => code.to_string(),
        None => "unknown".to_owned(),
    }
}

fn launch_stderr_suffix(tail: &str) -> String {
    if tail.is_empty() {
        String::new()
    } else {
        format!("; stderr:\n{tail}")
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChildExited { exit_code, tail } => write!(
                f,
                "the launched sidecar exited before it became ready (exit code {}){}",
                launch_exit_code(*exit_code),
                launch_stderr_suffix(tail)
            ),
            Self::PinMismatch => {
                f.write_str("the launched sidecar did not present the minted certificate")
            }
            Self::NotReady {
                attempts,
                exit_code,
                tail,
            } => write!(
                f,
                "the launched sidecar did not become ready after {attempts} attempts (exit code {}){}",
                launch_exit_code(*exit_code),
                launch_stderr_suffix(tail)
            ),
            Self::Timeout { timeout_ms } => write!(
                f,
                "the launched sidecar did not accept a connection within {timeout_ms} ms"
            ),
        }
    }
}

impl Error for LaunchError {}

/// A transport failure with its diagnostic message and optional typed source.
#[derive(Debug)]
pub(crate) struct TransportError {
    message: String,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl TransportError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    pub(crate) fn with_source(
        message: impl Into<String>,
        source: impl Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            message: message.into(),
            source: Some(Box::new(source)),
        }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for TransportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_deref()
            .map(|error| error as &(dyn Error + 'static))
    }
}

/// The classified outcome of a failed sidecar establishment.
#[derive(Debug)]
pub enum EstablishOutcome {
    ConfigDefect(ConfigError),
    LaunchFailed(LaunchError),
    Transport(SidecarError),
}

/// Classify a sidecar establishment failure into its typed cause.
pub fn classify(error: SidecarError) -> EstablishOutcome {
    match error {
        SidecarError::Config(error) => EstablishOutcome::ConfigDefect(error),
        SidecarError::Launch(error) => EstablishOutcome::LaunchFailed(error),
        error => EstablishOutcome::Transport(error),
    }
}

/// The maximum bytes of diagnostic message text the host retains.
pub(crate) const DIAGNOSTIC_MESSAGE_LIMIT: usize = 4 * 1024;

/// Bound diagnostic text to [`DIAGNOSTIC_MESSAGE_LIMIT`] bytes on a UTF-8
/// character boundary and strip control characters other than newline and tab.
///
/// A hostile or buggy sidecar can return an unbounded, control-laden message;
/// every path that stores one passes it through here first.
pub(crate) fn bound_diagnostic_message(message: &str) -> String {
    let mut bounded = String::with_capacity(message.len().min(DIAGNOSTIC_MESSAGE_LIMIT));
    for character in message.chars() {
        if character.is_control() && character != '\n' && character != '\t' {
            continue;
        }
        if bounded.len() + character.len_utf8() > DIAGNOSTIC_MESSAGE_LIMIT {
            break;
        }
        bounded.push(character);
    }
    bounded
}

impl IpcError {
    /// Whether the peer rejected the client's authentication material.
    ///
    /// The connect functions report an auth rejection as `08001`
    /// (`SqlState::UnableToConnect`); the remaining established-handle caller
    /// (`SQLSetEnvAttr`) reports `08S01` (`SqlState::CommunicationLinkFailure`).
    pub fn is_auth_failure(&self) -> bool {
        matches!(self, Self::Unauthenticated)
    }

    /// Whether the peer rejected one request without damaging the transport.
    ///
    /// A server-reported failure is answered on the calling handle as
    /// `SQL_ERROR`/`HY000`; the channel stays open for later requests.
    pub fn is_server_failure(&self) -> bool {
        matches!(self, Self::Server { .. })
    }

    /// Whether this is a per-request failure answered as `SQL_ERROR`/`HY000`
    /// while the session stays usable.
    ///
    /// It covers a peer-reported rejection and a host-built request refused
    /// before enqueue for exceeding the transport's message bound.
    pub fn is_request_failure(&self) -> bool {
        matches!(self, Self::Server { .. } | Self::OversizeRequest { .. })
    }

    /// The request a server-reported failure belongs to, if any.
    pub fn failed_request_id(&self) -> Option<u64> {
        match self {
            Self::Server { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }

    /// Whether the caller must not tear the session down for this error.
    ///
    /// A missed deadline cancels the in-flight RPC and keeps the session,
    /// `Aborted` is the per-request sentinel, `Cancelled` is a queued request
    /// tripped by a cancel before its frame was written, `Server` is a
    /// per-request rejection the peer reported while the channel stayed intact,
    /// `OversizeRequest` is a host-built request refused before enqueue, and
    /// `Reestablish` is a failed transparent reopen that leaves the idle
    /// environment able to retry. Every other error remains fatal and shuts
    /// the sidecar down.
    pub fn transport_applied_fate(&self) -> bool {
        matches!(
            self,
            Self::Timeout { .. }
                | Self::Aborted
                | Self::Cancelled
                | Self::Server { .. }
                | Self::OversizeRequest { .. }
                | Self::Reestablish(_)
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    #[error("failed to connect to the gRPC sidecar: {0}")]
    Connect(#[source] IpcError),

    #[error("could not start the sidecar transport threads: {0}")]
    Thread(#[source] std::io::Error),

    #[error("could not start the sidecar process: {0}")]
    Launch(#[source] LaunchError),

    #[error("invalid gRPC client configuration: {0}")]
    Config(#[from] ConfigError),
}

#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error("invalid string length: {0}")]
    InvalidLength(i32),

    #[error("string exceeds the maximum allowed length")]
    StringTooLong,

    #[error("string is not valid UTF-16: lone surrogate")]
    InvalidUtf16,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn not_found_classifies_as_im002() {
        assert_eq!(
            ConfigError::NotFound {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
            }
            .sql_state(),
            "IM002"
        );
    }

    #[test]
    fn missing_property_classifies_as_im001() {
        assert_eq!(
            ConfigError::MissingProperty("protocol.type").sql_state(),
            "IM001"
        );
    }

    #[test]
    fn missing_registry_value_classifies_as_im001() {
        assert_eq!(
            ConfigError::MissingRegistryValue {
                property: "protocol.type",
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn unsupported_protocol_classifies_as_im001() {
        assert_eq!(
            ConfigError::UnsupportedProtocol("carrier-pigeon".to_owned()).sql_state(),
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
                value: "TransportEndpoint",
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
                value: "TransportEndpoint",
                kind: 4,
            }
            .sql_state(),
            "IM001"
        );
    }

    #[test]
    fn authentication_material_errors_classify_as_im001() {
        for error in [
            ConfigError::InvalidEndpoint {
                value: "grpc://host".to_owned(),
                reason: "only the https scheme is accepted",
            },
            ConfigError::IncompleteTlsIdentity,
            ConfigError::InvalidServerName {
                value: "bad name".to_owned(),
            },
            ConfigError::CredentialRequired {
                endpoint: "https://127.0.0.1".to_owned(),
            },
            ConfigError::LaunchMaterial {
                reason: "the certificate could not be generated".to_owned(),
            },
            ConfigError::UnreadableMaterial {
                path: PathBuf::from(r"C:\missing\ca.pem"),
                source: Error::from(ErrorKind::NotFound),
            },
            ConfigError::EmptyMaterialFile {
                path: PathBuf::from(r"C:\empty\ca.pem"),
            },
            ConfigError::EmptyTokenFile {
                path: PathBuf::from(r"C:\empty\token"),
            },
            ConfigError::InvalidTokenValue {
                property: "transport.token",
            },
            ConfigError::InvalidTlsMaterial {
                path: PathBuf::from(r"C:\bad\ca.pem"),
            },
            ConfigError::EndpointResolution {
                host: "localhost".to_owned(),
            },
            ConfigError::SystemTrustRoots,
        ] {
            assert_eq!(error.sql_state(), "IM001", "{error}");
        }
    }

    #[test]
    fn launch_error_display_includes_exit_code_and_stderr_tail() {
        assert_eq!(
            LaunchError::ChildExited {
                exit_code: Some(7),
                tail: "marker".into(),
            }
            .to_string(),
            "the launched sidecar exited before it became ready (exit code 7); stderr:\nmarker"
        );
        assert_eq!(
            LaunchError::ChildExited {
                exit_code: Some(-1073741819),
                tail: String::new(),
            }
            .to_string(),
            "the launched sidecar exited before it became ready (exit code -1073741819)"
        );
        assert_eq!(
            LaunchError::ChildExited {
                exit_code: None,
                tail: String::new(),
            }
            .to_string(),
            "the launched sidecar exited before it became ready (exit code unknown)"
        );
        assert_eq!(
            LaunchError::NotReady {
                attempts: 3,
                exit_code: Some(2),
                tail: "boom".into(),
            }
            .to_string(),
            "the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\nboom"
        );
        assert_eq!(
            LaunchError::NotReady {
                attempts: 3,
                exit_code: None,
                tail: String::new(),
            }
            .to_string(),
            "the launched sidecar did not become ready after 3 attempts (exit code unknown)"
        );
        let pin = LaunchError::PinMismatch.to_string();
        assert_eq!(
            pin,
            "the launched sidecar did not present the minted certificate"
        );
        let timeout = LaunchError::Timeout { timeout_ms: 1500 }.to_string();
        assert_eq!(
            timeout,
            "the launched sidecar did not accept a connection within 1500 ms"
        );
        for text in [pin, timeout] {
            assert!(!text.contains("exit code"), "{text}");
            assert!(!text.contains("stderr"), "{text}");
        }
    }

    #[test]
    fn stderr_capture_start_failure_is_host_only_im001() {
        let error = ConfigError::StderrCapture {
            reason: "the stderr reader thread could not be started: boom".into(),
        };
        assert_eq!(error.sql_state(), "IM001");
        assert_eq!(
            error.to_string(),
            "could not start the launch stderr capture: the stderr reader thread could not be started: boom"
        );
        assert!(matches!(
            classify(SidecarError::Config(error)),
            EstablishOutcome::ConfigDefect(_)
        ));
        assert!(
            SidecarError::Config(ConfigError::StderrCapture {
                reason: "the stderr reader thread could not be started: boom".into(),
            })
            .to_string()
            .contains(
                "invalid gRPC client configuration: could not start the launch stderr capture: the stderr reader thread could not be started: boom"
            )
        );
    }

    #[test]
    fn unauthenticated_is_an_auth_failure() {
        assert!(IpcError::Unauthenticated.is_auth_failure());
        assert!(!IpcError::Closed.is_auth_failure());
        assert!(!IpcError::Aborted.is_auth_failure());
        assert_eq!(
            IpcError::Unauthenticated.to_string(),
            "the sidecar rejected the client credentials"
        );
    }

    #[test]
    fn server_failure_is_non_fatal_and_names_the_peer_error() {
        let error = IpcError::Server {
            request_id: 7,
            code: "Internal".to_owned(),
            message: "sidecar handler panicked".to_owned(),
        };
        assert!(error.is_server_failure());
        assert_eq!(error.failed_request_id(), Some(7));
        assert!(error.transport_applied_fate());
        assert!(!error.is_auth_failure());
        assert_eq!(
            error.to_string(),
            "the sidecar reported a server failure (Internal): sidecar handler panicked"
        );
    }

    #[test]
    fn invalid_launch_args_diagnostic_omits_the_value() {
        let error = ConfigError::InvalidLaunchArgs {
            value: "launch-args-sentinel".to_owned(),
            reason: "the host supplies --bind 127.0.0.1:<port>; remove the bind option",
        };
        let rendered = error.to_string();
        assert!(
            !rendered.contains("launch-args-sentinel"),
            "the registry text is not echoed: {rendered}"
        );
        assert_eq!(
            rendered,
            "invalid SidecarLaunchArgs: the host supplies --bind 127.0.0.1:<port>; remove the bind option"
        );

        let path = ConfigError::InvalidLaunchPath {
            value: r"C:\sidecar\launch-path-sentinel.exe".to_owned(),
            reason: "the file does not exist",
        };
        assert!(
            path.to_string()
                .contains(r"C:\sidecar\launch-path-sentinel.exe")
        );
    }

    #[test]
    fn invalid_launch_values_are_redacted_in_debug() {
        let args = ConfigError::InvalidLaunchArgs {
            value: "launch-args-sentinel".to_owned(),
            reason: "the host supplies --bind 127.0.0.1:<port>; remove the bind option",
        };
        let rendered = format!("{args:?}");
        assert!(
            !rendered.contains("launch-args-sentinel"),
            "the registry text is not echoed: {rendered}"
        );
        assert!(rendered.contains("InvalidLaunchArgs"), "{rendered}");
        assert!(
            rendered.contains("the host supplies --bind 127.0.0.1:<port>"),
            "{rendered}"
        );

        let path = ConfigError::InvalidLaunchPath {
            value: r"C:\sidecar\launch-path-sentinel.exe".to_owned(),
            reason: "the file does not exist",
        };
        let rendered = format!("{path:?}");
        assert!(
            !rendered.contains("launch-path-sentinel"),
            "the registry path is not echoed: {rendered}"
        );
        assert!(rendered.contains("InvalidLaunchPath"), "{rendered}");
        assert!(rendered.contains("the file does not exist"), "{rendered}");
    }

    #[test]
    fn oversize_request_is_a_non_fatal_request_failure() {
        let error = IpcError::OversizeRequest {
            encoded_len: 64 * 1024 * 1024 + 1,
            limit: 64 * 1024 * 1024,
        };
        assert!(error.is_request_failure());
        assert!(!error.is_server_failure());
        assert!(error.transport_applied_fate());
        assert_eq!(error.failed_request_id(), None);
        assert!(error.to_string().contains("exceeds the 67108864-byte"));
    }
}
