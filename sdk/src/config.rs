//! Driver configuration: the `ODBCINST.INI` driver key and its values.
//!
//! The resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key (64-bit view) is
//! the only production configuration source. Values are `REG_SZ` strings; an
//! empty value counts as absent. The subkey follows the driver identifier: an
//! explicit `lpszDriver` or `DRIVER=` value, or a resolved DSN's `Driver=`
//! value; a DLL path matches the entry whose `Driver` value is that path;
//! otherwise `flex-odbc`.
//!
//! `FLEX_ODBC_ODBCINST_ROOT` is a test/deployment seam that names a registry
//! path relative to `HKCU`; it mirrors `FLEX_ODBC_ODBCINI_ROOT`. Production
//! never sets it. A set base with no driver subkey is `NotFound`, not a
//! fallback.
//!
//! The process current directory is never searched: the DLL is loaded into
//! arbitrary host applications, and a document folder should never be able to
//! supply the driver's configuration.

use std::path::PathBuf;
use std::time::Duration;

use crate::error::ConfigError;
use crate::platform;
use crate::transport::TransportEndpoint;

/// The test/deployment registry-base override, relative to `HKCU`.
pub const ODBCINST_ROOT_ENV: &str = "FLEX_ODBC_ODBCINST_ROOT";

/// Driver name registered by a setup DLL or installer. The registry driver
/// entry lives under `ODBCINST.INI\<DRIVER_NAME>`.
pub const DRIVER_NAME: &str = "flex-odbc";

pub const REGISTRY_SIDECAR_COMMAND: &str = "SidecarCommand";
pub const REGISTRY_PROTOCOL_TYPE: &str = "ProtocolType";
pub const REGISTRY_TRANSPORT_TYPE: &str = "TransportType";
pub const REGISTRY_TRANSPORT_ENDPOINT: &str = "TransportEndpoint";
pub const REGISTRY_TRANSPORT_TLS_CA: &str = "TransportTlsCa";
pub const REGISTRY_TRANSPORT_TLS_CERT: &str = "TransportTlsCert";
pub const REGISTRY_TRANSPORT_TLS_KEY: &str = "TransportTlsKey";
pub const REGISTRY_TRANSPORT_TLS_SERVER_NAME: &str = "TransportTlsServerName";
pub const REGISTRY_TRANSPORT_TOKEN_FILE: &str = "TransportTokenFile";
pub const REGISTRY_IPC_TIMEOUT_MS: &str = "IpcTimeoutMs";
pub const REGISTRY_SETUP_SCHEMA: &str = "SetupSchema";
pub const REGISTRY_SETUP_PROVIDER: &str = "SetupProvider";

/// The former property keys, retained as diagnostic names.
pub const PROPERTY_IMPLEMENTATION_CMD: &str = "implementation.cmd";
pub const PROPERTY_PROTOCOL_TYPE: &str = "protocol.type";
pub const PROPERTY_TRANSPORT_TYPE: &str = "transport.type";
pub const PROPERTY_TRANSPORT_ENDPOINT: &str = "transport.endpoint";
pub const PROPERTY_TRANSPORT_TLS_CA: &str = "transport.tls.ca";
pub const PROPERTY_TRANSPORT_TLS_CERT: &str = "transport.tls.cert";
pub const PROPERTY_TRANSPORT_TLS_KEY: &str = "transport.tls.key";
pub const PROPERTY_TRANSPORT_TLS_SERVER_NAME: &str = "transport.tls.server_name";
pub const PROPERTY_TRANSPORT_TOKEN_FILE: &str = "transport.token.file";
pub const PROPERTY_IPC_TIMEOUT_MS: &str = "ipc.timeout.ms";
pub const PROPERTY_SETUP_SCHEMA: &str = "setup.schema";
pub const PROPERTY_SETUP_PROVIDER: &str = "setup.provider";

/// The authentication values accepted only with `TransportType=grpc`, paired
/// with the former property key used in diagnostics.
pub const TRANSPORT_AUTH_VALUES: [(&str, &str); 5] = [
    (REGISTRY_TRANSPORT_TLS_CA, PROPERTY_TRANSPORT_TLS_CA),
    (REGISTRY_TRANSPORT_TLS_CERT, PROPERTY_TRANSPORT_TLS_CERT),
    (REGISTRY_TRANSPORT_TLS_KEY, PROPERTY_TRANSPORT_TLS_KEY),
    (
        REGISTRY_TRANSPORT_TLS_SERVER_NAME,
        PROPERTY_TRANSPORT_TLS_SERVER_NAME,
    ),
    (REGISTRY_TRANSPORT_TOKEN_FILE, PROPERTY_TRANSPORT_TOKEN_FILE),
];

/// The `ODBCINST.INI` base key, in production under `HKLM`.
const ODBCINST_INI: &str = r"SOFTWARE\ODBC\ODBCINST.INI";

/// Per-request deadline used when `IpcTimeoutMs` is not configured.
pub const DEFAULT_IPC_TIMEOUT_MS: u64 = 30_000;

/// The selected message channel. `TransportType` is absent or empty means
/// `Pipe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportType {
    /// A local sidecar process over anonymous pipes.
    Pipe,
    /// A remote endpoint over TLS.
    Grpc,
}

/// The raw gRPC authentication values from the driver key.
///
/// Resolution into TLS material and a token happens at
/// `SQLAllocHandle(ENV)`, because a file is read once then (ADR 0008
/// decision 2). Empty values are absent and never stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrpcAuthKeys {
    /// PEM trust-root file; the system store when absent.
    pub ca: Option<PathBuf>,
    /// PEM client certificate chain file.
    pub cert: Option<PathBuf>,
    /// PEM unencrypted client private-key file.
    pub key: Option<PathBuf>,
    /// Verification and SNI name override.
    pub server_name: Option<String>,
    /// Token file path; the only token source.
    pub token_file: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    /// The selected transport.
    pub transport_type: TransportType,
    /// Shell command that starts the sidecar; `Some` only for `Pipe`.
    pub implementation_cmd: Option<String>,
    /// Wire protocol name; only `protobuf` is meaningful today.
    pub protocol_type: String,
    /// Remote endpoint; `Some` only for `Grpc`.
    pub transport_endpoint: Option<TransportEndpoint>,
    /// Raw gRPC authentication values; empty for `Pipe`.
    pub grpc_auth: GrpcAuthKeys,
    /// Per-request deadline in milliseconds; `0` disables it.
    pub ipc_timeout_ms: u64,
    /// Raw `SetupSchema` value.
    pub setup_schema: Option<PathBuf>,
    /// Raw `SetupProvider` value.
    pub setup_provider: Option<String>,
}

impl DriverConfig {
    /// The per-request deadline, or `None` when `IpcTimeoutMs=0`.
    pub fn ipc_timeout(&self) -> Option<Duration> {
        (self.ipc_timeout_ms != 0).then(|| Duration::from_millis(self.ipc_timeout_ms))
    }

    /// Resolve the endpoint classification, credentials, and TLS/token
    /// material. `base` is the DLL directory; relative material paths resolve
    /// against it.
    #[cfg(feature = "grpc")]
    pub fn grpc_client_plan(
        &self,
        base: &std::path::Path,
    ) -> Result<crate::transport::GrpcClientPlan, ConfigError> {
        crate::transport::build_grpc_client_plan(self, base)
    }
}

/// Test-only constructor for code that needs a gRPC `DriverConfig` without a
/// registry key.
#[cfg(all(test, feature = "grpc"))]
impl DriverConfig {
    pub(crate) fn test_grpc(endpoint: &str, auth: GrpcAuthKeys) -> Self {
        Self {
            transport_type: TransportType::Grpc,
            implementation_cmd: None,
            protocol_type: "protobuf".to_owned(),
            transport_endpoint: Some(
                TransportEndpoint::parse(endpoint).expect("a valid test endpoint"),
            ),
            grpc_auth: auth,
            ipc_timeout_ms: DEFAULT_IPC_TIMEOUT_MS,
            setup_schema: None,
            setup_provider: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: DriverConfig,
    /// Relative sidecar commands and material paths resolve against this
    /// directory: the DLL directory, or an empty path when unknown.
    pub base: PathBuf,
}

/// The resolved `ODBCINST.INI` driver entry to read.
///
/// Production resolves `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` from the
/// driver identifier. Tests inject `HKCU` and a throwaway base with a
/// `flex-odbc` subkey.
#[derive(Debug, Clone)]
pub(crate) struct RegistryLocation {
    #[cfg(windows)]
    root: platform::registry::Root,
    hive: &'static str,
    path: String,
}

impl RegistryLocation {
    fn resolve(base: &RegistryBase, identifier: Option<&str>) -> Result<Self, ConfigError> {
        let path = resolve_driver_key(base, identifier)?;
        Ok(Self {
            #[cfg(windows)]
            root: base.root,
            hive: base.hive,
            path,
        })
    }

    fn display(&self) -> String {
        format!(r"{}\{}", self.hive, self.path)
    }
}

/// The `ODBCINST.INI` base that a driver key is resolved beneath.
#[derive(Debug, Clone)]
pub(crate) struct RegistryBase {
    #[cfg(windows)]
    root: platform::registry::Root,
    hive: &'static str,
    path: String,
}

impl RegistryBase {
    fn production() -> Self {
        #[cfg(windows)]
        {
            if let Some(path) = odbcinst_root_override() {
                return Self {
                    root: platform::registry::Root::CurrentUser,
                    hive: "HKCU",
                    path,
                };
            }
            Self {
                root: platform::registry::Root::LocalMachine,
                hive: "HKLM",
                path: ODBCINST_INI.to_owned(),
            }
        }
        #[cfg(not(windows))]
        {
            Self {
                hive: "HKLM",
                path: ODBCINST_INI.to_owned(),
            }
        }
    }

    fn subkey(&self, name: &str) -> String {
        format!(r"{}\{}", self.path, name)
    }

    #[cfg(windows)]
    fn display(&self) -> String {
        format!(r"{}\{}", self.hive, self.path)
    }
}

/// The `FLEX_ODBC_ODBCINST_ROOT` override: a registry path relative to
/// `HKCU`, with surrounding backslashes trimmed. Empty or unset is production.
#[cfg(windows)]
fn odbcinst_root_override() -> Option<String> {
    let value = std::env::var_os(ODBCINST_ROOT_ENV)?;
    let text = value.to_string_lossy();
    let trimmed = text.trim_matches('\\');
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Choose the driver identifier: an explicit `lpszDriver` or `DRIVER=` value
/// wins over a resolved DSN's `Driver=`. Blank counts as absent.
pub fn select_driver_identifier<'a>(
    explicit: Option<&'a str>,
    dsn_driver: Option<&'a str>,
) -> Option<&'a str> {
    explicit
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| dsn_driver.map(str::trim).filter(|value| !value.is_empty()))
}

/// Whether an identifier names a DLL path rather than a driver description.
#[cfg(windows)]
fn looks_like_driver_path(identifier: &str) -> bool {
    identifier.contains(['\\', '/']) || identifier.to_ascii_lowercase().ends_with(".dll")
}

/// Resolve the ODBCINST.INI subkey name for `identifier`.
#[cfg(windows)]
fn resolve_driver_key(
    base: &RegistryBase,
    identifier: Option<&str>,
) -> Result<String, ConfigError> {
    use platform::registry::RegistryValueError;

    let Some(identifier) = identifier.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(base.subkey(DRIVER_NAME));
    };

    // Step 2: the identifier itself may be a registered subkey name, either a
    // driver description or a DLL path.
    let direct = base.subkey(identifier);
    match platform::registry::open(base.root, &direct) {
        Ok(Some(_)) => return Ok(direct),
        Ok(None) => {}
        Err(code) => {
            return Err(ConfigError::RegistryOpen {
                key: format!(r"{}\{}", base.hive, direct),
                code,
            });
        }
    }

    // Step 3: a path-like identifier matches a subkey's `Driver` value.
    if looks_like_driver_path(identifier) {
        let base_display = base.display();
        let Some(key) = platform::registry::open(base.root, &base.path).map_err(|code| {
            ConfigError::RegistryOpen {
                key: base_display.clone(),
                code,
            }
        })?
        else {
            return Ok(base.subkey(DRIVER_NAME));
        };
        let mut names =
            platform::registry::enum_subkeys(&key).map_err(|code| ConfigError::RegistryEnum {
                key: base_display.clone(),
                code,
            })?;
        names.sort_by_key(|name| name.to_ascii_lowercase());

        let target = identifier.replace('/', "\\");
        let target = target.trim();
        for name in names {
            let path = base.subkey(&name);
            let display = format!(r"{}\{}", base.hive, path);
            let Some(subkey) = platform::registry::open(base.root, &path).map_err(|code| {
                ConfigError::RegistryOpen {
                    key: display.clone(),
                    code,
                }
            })?
            else {
                continue;
            };
            match platform::registry::read_string(&subkey, "Driver") {
                Ok(Some(value)) if value.eq_ignore_ascii_case(target) => {
                    return Ok(path);
                }
                Ok(_) => {}
                Err(RegistryValueError::Read(code)) => {
                    return Err(ConfigError::RegistryRead {
                        key: display,
                        value: "Driver",
                        code,
                    });
                }
                // A non-string `Driver` value cannot name a DLL path.
                Err(RegistryValueError::Type(_)) => {}
            }
        }
    }

    // Step 4: the built-in fallback.
    Ok(base.subkey(DRIVER_NAME))
}

#[cfg(not(windows))]
fn resolve_driver_key(
    base: &RegistryBase,
    _identifier: Option<&str>,
) -> Result<String, ConfigError> {
    Ok(base.subkey(DRIVER_NAME))
}

/// Registry values read from the driver entry. Each is optional because an
/// absent value is absent, not an error.
#[derive(Debug, Default, Clone)]
struct RegistryValues {
    sidecar_command: Option<String>,
    protocol_type: Option<String>,
    transport_type: Option<String>,
    transport_endpoint: Option<String>,
    tls_ca: Option<String>,
    tls_cert: Option<String>,
    tls_key: Option<String>,
    tls_server_name: Option<String>,
    token_file: Option<String>,
    ipc_timeout_ms: Option<String>,
    setup_schema: Option<String>,
    setup_provider: Option<String>,
}

impl RegistryValues {
    /// Whether the key supplies any connection configuration. Setup values and
    /// `IpcTimeoutMs` do not count: they must not turn an otherwise empty key
    /// into a usable configuration.
    fn has_any_connection_value(&self) -> bool {
        [
            &self.sidecar_command,
            &self.protocol_type,
            &self.transport_type,
            &self.transport_endpoint,
            &self.tls_ca,
            &self.tls_cert,
            &self.tls_key,
            &self.tls_server_name,
            &self.token_file,
        ]
        .into_iter()
        .any(|value| value.as_deref().is_some_and(|value| !value.is_empty()))
    }
}

impl DriverConfig {
    pub fn load() -> Result<LoadedConfig, ConfigError> {
        Self::load_for_driver(None)
    }

    /// Load the configuration for a driver identifier, resolving its
    /// ODBCINST.INI key. `None` selects the `flex-odbc` fallback key.
    pub fn load_for_driver(identifier: Option<&str>) -> Result<LoadedConfig, ConfigError> {
        Self::load_for_driver_in(&RegistryBase::production(), identifier)
    }

    fn load_for_driver_in(
        base: &RegistryBase,
        identifier: Option<&str>,
    ) -> Result<LoadedConfig, ConfigError> {
        let registry = RegistryLocation::resolve(base, identifier)?;
        let values = read_registry(&registry)?;
        if !values.has_any_connection_value() {
            return Err(ConfigError::NotFound {
                key: registry.display(),
            });
        }
        let config = Self::resolve(&values, &registry.display())?;
        Ok(LoadedConfig {
            config,
            base: platform::current_module_dir().unwrap_or_default(),
        })
    }

    /// Validate and merge the driver-key values. `key` is the resolved key
    /// used in a missing-value diagnostic.
    fn resolve(values: &RegistryValues, key: &str) -> Result<Self, ConfigError> {
        let value = |value: &Option<String>| {
            value
                .as_deref()
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let missing = |property: &'static str| ConfigError::MissingRegistryValue {
            property,
            key: key.to_owned(),
        };
        let inapplicable = |property: &'static str, value: String| {
            ConfigError::InapplicableTransportProperty { property, value }
        };

        let transport_type = match value(&values.transport_type).as_deref() {
            Some(value) if value.eq_ignore_ascii_case("pipe") => TransportType::Pipe,
            Some(value) if value.eq_ignore_ascii_case("grpc") => TransportType::Grpc,
            Some(value) => return Err(ConfigError::InvalidTransportType(value.to_owned())),
            None => TransportType::Pipe,
        };

        // `IpcTimeoutMs` is the one value where empty is invalid, not absent.
        let ipc_timeout_ms = match values.ipc_timeout_ms.as_deref() {
            None => DEFAULT_IPC_TIMEOUT_MS,
            Some(value) => value
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidIpcTimeout(value.to_owned()))?,
        };

        let grpc_auth = GrpcAuthKeys {
            ca: value(&values.tls_ca).map(PathBuf::from),
            cert: value(&values.tls_cert).map(PathBuf::from),
            key: value(&values.tls_key).map(PathBuf::from),
            server_name: value(&values.tls_server_name),
            token_file: value(&values.token_file).map(PathBuf::from),
        };

        let (implementation_cmd, protocol_type, transport_endpoint) = match transport_type {
            TransportType::Pipe => {
                if let Some(endpoint) = value(&values.transport_endpoint) {
                    return Err(inapplicable(PROPERTY_TRANSPORT_ENDPOINT, endpoint));
                }
                for (registry, property) in TRANSPORT_AUTH_VALUES {
                    let present = match registry {
                        REGISTRY_TRANSPORT_TLS_CA => value(&values.tls_ca),
                        REGISTRY_TRANSPORT_TLS_CERT => value(&values.tls_cert),
                        REGISTRY_TRANSPORT_TLS_KEY => value(&values.tls_key),
                        REGISTRY_TRANSPORT_TLS_SERVER_NAME => value(&values.tls_server_name),
                        REGISTRY_TRANSPORT_TOKEN_FILE => value(&values.token_file),
                        _ => None,
                    };
                    if let Some(present) = present {
                        return Err(inapplicable(property, present));
                    }
                }
                let command = value(&values.sidecar_command)
                    .ok_or_else(|| missing(PROPERTY_IMPLEMENTATION_CMD))?;
                let protocol =
                    value(&values.protocol_type).ok_or_else(|| missing(PROPERTY_PROTOCOL_TYPE))?;
                (Some(command), protocol, None)
            }
            TransportType::Grpc => {
                let protocol =
                    value(&values.protocol_type).ok_or_else(|| missing(PROPERTY_PROTOCOL_TYPE))?;
                let endpoint = value(&values.transport_endpoint)
                    .ok_or_else(|| missing(PROPERTY_TRANSPORT_ENDPOINT))?;
                let endpoint = TransportEndpoint::parse(&endpoint)?;
                if grpc_auth.cert.is_some() != grpc_auth.key.is_some() {
                    return Err(ConfigError::IncompleteTlsIdentity);
                }
                if let Some(command) = value(&values.sidecar_command) {
                    return Err(inapplicable(PROPERTY_IMPLEMENTATION_CMD, command));
                }
                (None, protocol, Some(endpoint))
            }
        };

        Ok(Self {
            transport_type,
            implementation_cmd,
            protocol_type,
            transport_endpoint,
            grpc_auth,
            ipc_timeout_ms,
            setup_schema: value(&values.setup_schema).map(PathBuf::from),
            setup_provider: value(&values.setup_provider),
        })
    }
}

#[cfg(windows)]
fn read_registry(location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    use platform::registry::RegistryValueError;

    let Some(key) = platform::registry::open(location.root, &location.path).map_err(|code| {
        ConfigError::RegistryOpen {
            key: location.display(),
            code,
        }
    })?
    else {
        return Ok(RegistryValues::default());
    };

    let read = |name: &'static str| -> Result<Option<String>, ConfigError> {
        platform::registry::read_string(&key, name).map_err(|error| match error {
            RegistryValueError::Read(code) => ConfigError::RegistryRead {
                key: location.display(),
                value: name,
                code,
            },
            RegistryValueError::Type(kind) => ConfigError::RegistryType {
                key: location.display(),
                value: name,
                kind,
            },
        })
    };

    Ok(RegistryValues {
        sidecar_command: read(REGISTRY_SIDECAR_COMMAND)?,
        protocol_type: read(REGISTRY_PROTOCOL_TYPE)?,
        transport_type: read(REGISTRY_TRANSPORT_TYPE)?,
        transport_endpoint: read(REGISTRY_TRANSPORT_ENDPOINT)?,
        tls_ca: read(REGISTRY_TRANSPORT_TLS_CA)?,
        tls_cert: read(REGISTRY_TRANSPORT_TLS_CERT)?,
        tls_key: read(REGISTRY_TRANSPORT_TLS_KEY)?,
        tls_server_name: read(REGISTRY_TRANSPORT_TLS_SERVER_NAME)?,
        token_file: read(REGISTRY_TRANSPORT_TOKEN_FILE)?,
        ipc_timeout_ms: read(REGISTRY_IPC_TIMEOUT_MS)?,
        setup_schema: read(REGISTRY_SETUP_SCHEMA)?,
        setup_provider: read(REGISTRY_SETUP_PROVIDER)?,
    })
}

#[cfg(not(windows))]
fn read_registry(_location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    Ok(RegistryValues::default())
}

/// Test-only driver key used by the SDK unit tests.
#[cfg(all(test, windows))]
pub(crate) mod test_support {
    use super::*;

    /// A throwaway `HKCU\SOFTWARE\FlexOdbcTests\...` ODBCINST.INI-style base
    /// with a `flex-odbc` driver subkey. It sets `FLEX_ODBC_ODBCINST_ROOT` and
    /// deletes the tree and restores the environment on drop, so a failed
    /// assertion still cleans up.
    pub(crate) struct TestDriverKey {
        base: RegistryBase,
        key: Option<platform::registry::Key>,
        previous: Option<std::ffi::OsString>,
    }

    impl TestDriverKey {
        fn with_driver_key(create_driver: bool) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = format!(
                r"SOFTWARE\FlexOdbcTests\test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let base = RegistryBase {
                root: platform::registry::Root::CurrentUser,
                hive: "HKCU",
                path,
            };
            let previous = std::env::var_os(ODBCINST_ROOT_ENV);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(ODBCINST_ROOT_ENV, &base.path) };

            let key = if create_driver {
                let driver_path = base.subkey(DRIVER_NAME);
                Some(platform::registry::create(base.root, &driver_path).expect(
                    "create the HKCU test key; the test needs permission to create keys under \
                     HKCU\\SOFTWARE\\FlexOdbcTests",
                ))
            } else {
                platform::registry::create(base.root, &base.path).expect(
                    "create the HKCU test base; the test needs permission to create keys under \
                     HKCU\\SOFTWARE\\FlexOdbcTests",
                );
                None
            };
            Self {
                base,
                key,
                previous,
            }
        }

        /// A base with a writable `flex-odbc` driver subkey.
        pub(crate) fn new() -> Self {
            Self::with_driver_key(true)
        }

        /// A base with no `flex-odbc` subkey.
        pub(crate) fn empty() -> Self {
            Self::with_driver_key(false)
        }

        /// A key that loads but is unusable: `SidecarCommand` only.
        pub(crate) fn unusable() -> Self {
            let key = Self::new();
            key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
            key
        }

        pub(crate) fn set(&self, name: &str, value: &str) {
            let key = self.key.as_ref().expect("the test key is open");
            platform::registry::write_string(key, name, value)
                .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
        }

        pub(crate) fn set_u32(&self, name: &str, value: u32) {
            let key = self.key.as_ref().expect("the test key is open");
            platform::registry::write_u32(key, name, value)
                .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
        }

        pub(crate) fn create_subkey(&self, name: &str) -> platform::registry::Key {
            let path = self.base.subkey(name);
            platform::registry::create(self.base.root, &path)
                .unwrap_or_else(|code| panic!("create subkey {name}: Windows error {code}"))
        }

        pub(crate) fn base(&self) -> &RegistryBase {
            &self.base
        }

        pub(crate) fn path(&self) -> &str {
            &self.base.path
        }
    }

    impl Drop for TestDriverKey {
        fn drop(&mut self) {
            self.key.take();
            let _ = platform::registry::delete(self.base.root, &self.base.path);
            // SAFETY: as in `with_driver_key`.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINST_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINST_ROOT_ENV),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    use test_support::TestDriverKey;

    #[cfg(windows)]
    fn load(key: &TestDriverKey) -> Result<LoadedConfig, ConfigError> {
        DriverConfig::load_for_driver_in(key.base(), None)
    }

    #[cfg(windows)]
    fn load_named(key: &TestDriverKey, identifier: &str) -> Result<LoadedConfig, ConfigError> {
        DriverConfig::load_for_driver_in(key.base(), Some(identifier))
    }

    #[cfg(windows)]
    fn pipe_key() -> TestDriverKey {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key
    }

    #[cfg(windows)]
    #[test]
    fn registry_pipe_minimal_loads() {
        let key = pipe_key();
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.transport_endpoint, None);
        assert_eq!(loaded.config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
        assert_eq!(
            loaded.config.ipc_timeout(),
            Some(Duration::from_millis(DEFAULT_IPC_TIMEOUT_MS))
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_empty_transport_type_defaults_to_pipe() {
        let key = pipe_key();
        key.set(REGISTRY_TRANSPORT_TYPE, "");
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(loaded.config.transport_endpoint, None);
    }

    #[cfg(windows)]
    #[test]
    fn registry_explicit_pipe_transport_loads() {
        let key = pipe_key();
        key.set(REGISTRY_TRANSPORT_TYPE, "pipe");
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
        assert_eq!(loaded.config.transport_endpoint, None);
    }

    #[cfg(windows)]
    #[test]
    fn registry_transport_type_is_case_insensitive() {
        let pipe = pipe_key();
        pipe.set(REGISTRY_TRANSPORT_TYPE, "PIPE");
        assert_eq!(
            load(&pipe).expect("pipe").config.transport_type,
            TransportType::Pipe
        );

        let grpc = TestDriverKey::new();
        grpc.set(REGISTRY_TRANSPORT_TYPE, "GRPC");
        grpc.set(REGISTRY_TRANSPORT_ENDPOINT, "https://host:443");
        grpc.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        assert_eq!(
            load(&grpc).expect("grpc").config.transport_type,
            TransportType::Grpc
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_invalid_transport_type_im001() {
        let key = pipe_key();
        key.set(REGISTRY_TRANSPORT_TYPE, "socket");
        let error = load(&key).expect_err("invalid selector");
        assert!(matches!(
            &error,
            ConfigError::InvalidTransportType(value) if value == "socket"
        ));
        assert!(error.to_string().contains("socket"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_pipe_missing_sidecar_command_im001() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        let error = load(&key).expect_err("missing command");
        match &error {
            ConfigError::MissingRegistryValue { property, key } => {
                assert_eq!(*property, "implementation.cmd");
                assert!(key.contains("flex-odbc"), "{key}");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_pipe_missing_protocol_type_im001() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        let error = load(&key).expect_err("missing protocol");
        assert!(matches!(
            &error,
            ConfigError::MissingRegistryValue {
                property: "protocol.type",
                ..
            }
        ));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_pipe_with_transport_endpoint_im001() {
        let key = pipe_key();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://host:443");
        let error = load(&key).expect_err("inapplicable endpoint");
        match &error {
            ConfigError::InapplicableTransportProperty { property, value } => {
                assert_eq!(*property, "transport.endpoint");
                assert_eq!(value, "https://host:443");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_pipe_with_each_tls_and_token_file_value_im001() {
        for (registry, property, value) in [
            (REGISTRY_TRANSPORT_TLS_CA, "transport.tls.ca", "ca.pem"),
            (
                REGISTRY_TRANSPORT_TLS_CERT,
                "transport.tls.cert",
                "cert.pem",
            ),
            (REGISTRY_TRANSPORT_TLS_KEY, "transport.tls.key", "key.pem"),
            (
                REGISTRY_TRANSPORT_TLS_SERVER_NAME,
                "transport.tls.server_name",
                "server.example",
            ),
            (
                REGISTRY_TRANSPORT_TOKEN_FILE,
                "transport.token.file",
                "token",
            ),
        ] {
            let key = pipe_key();
            key.set(registry, value);
            let error = load(&key).expect_err("inapplicable auth value");
            assert!(
                matches!(
                    &error,
                    ConfigError::InapplicableTransportProperty { property: actual, .. }
                        if *actual == property
                ),
                "{property}: {error}"
            );
            assert_eq!(error.sql_state(), "IM001");

            let empty = pipe_key();
            empty.set(registry, "");
            load(&empty).expect("an empty value counts as absent");
        }

        // The literal and environment token names are unknown values now.
        let key = pipe_key();
        key.set("TransportToken", "literal-secret");
        key.set("TransportTokenEnv", "FLEX_TOKEN");
        let loaded = load(&key).expect("unknown token values are ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
    }

    #[cfg(windows)]
    fn grpc_key() -> TestDriverKey {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_TYPE, "grpc");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://host:443");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_parses_endpoint_and_protocol() {
        let key = grpc_key();
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.transport_type, TransportType::Grpc);
        assert_eq!(loaded.config.implementation_cmd, None);
        assert_eq!(
            loaded.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://host:443").expect("parse"))
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_missing_endpoint_im001() {
        for endpoint in [None, Some("")] {
            let key = TestDriverKey::new();
            key.set(REGISTRY_TRANSPORT_TYPE, "grpc");
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            if let Some(endpoint) = endpoint {
                key.set(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
            }
            let error = load(&key).expect_err("missing endpoint");
            assert!(matches!(
                &error,
                ConfigError::MissingRegistryValue {
                    property: "transport.endpoint",
                    ..
                }
            ));
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_missing_protocol_type_im001() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_TYPE, "grpc");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://host:443");
        let error = load(&key).expect_err("missing protocol");
        assert!(matches!(
            &error,
            ConfigError::MissingRegistryValue {
                property: "protocol.type",
                ..
            }
        ));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_with_sidecar_command_im001() {
        let key = grpc_key();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        let error = load(&key).expect_err("inapplicable command");
        match &error {
            ConfigError::InapplicableTransportProperty { property, value } => {
                assert_eq!(*property, "implementation.cmd");
                assert_eq!(value, "sidecar.exe");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_cert_without_key_im001() {
        for (cert, key_value) in [(Some("cert.pem"), None::<&str>), (None, Some("key.pem"))] {
            let key = grpc_key();
            if let Some(cert) = cert {
                key.set(REGISTRY_TRANSPORT_TLS_CERT, cert);
            }
            if let Some(key_value) = key_value {
                key.set(REGISTRY_TRANSPORT_TLS_KEY, key_value);
            }
            let error = load(&key).expect_err("incomplete identity");
            assert!(matches!(error, ConfigError::IncompleteTlsIdentity));
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_tls_and_token_file_accepted() {
        let key = grpc_key();
        key.set(REGISTRY_TRANSPORT_TLS_CA, "ca.pem");
        key.set(REGISTRY_TRANSPORT_TLS_CERT, "cert.pem");
        key.set(REGISTRY_TRANSPORT_TLS_KEY, "key.pem");
        key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "server.example");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
        let loaded = load(&key).expect("load");
        assert_eq!(
            loaded.config.grpc_auth,
            GrpcAuthKeys {
                ca: Some(PathBuf::from("ca.pem")),
                cert: Some(PathBuf::from("cert.pem")),
                key: Some(PathBuf::from("key.pem")),
                server_name: Some("server.example".to_owned()),
                token_file: Some(PathBuf::from("token")),
            }
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_empty_value_counts_as_absent() {
        let key = pipe_key();
        for registry in [
            REGISTRY_TRANSPORT_TYPE,
            REGISTRY_TRANSPORT_ENDPOINT,
            REGISTRY_TRANSPORT_TLS_CA,
            REGISTRY_TRANSPORT_TLS_CERT,
            REGISTRY_TRANSPORT_TLS_KEY,
            REGISTRY_TRANSPORT_TLS_SERVER_NAME,
            REGISTRY_TRANSPORT_TOKEN_FILE,
            REGISTRY_SETUP_SCHEMA,
            REGISTRY_SETUP_PROVIDER,
        ] {
            key.set(registry, "");
        }
        let loaded = load(&key).expect("empty values count as absent");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(loaded.config.transport_endpoint, None);
        assert_eq!(loaded.config.grpc_auth, GrpcAuthKeys::default());
        assert_eq!(loaded.config.setup_schema, None);
        assert_eq!(loaded.config.setup_provider, None);

        // An empty required value is still absent, so it is a missing value.
        for (registry, property) in [
            (REGISTRY_SIDECAR_COMMAND, PROPERTY_IMPLEMENTATION_CMD),
            (REGISTRY_PROTOCOL_TYPE, PROPERTY_PROTOCOL_TYPE),
        ] {
            let key = pipe_key();
            key.set(registry, "");
            let error = load(&key).expect_err("an empty required value is missing");
            assert!(
                matches!(
                    &error,
                    ConfigError::MissingRegistryValue { property: actual, .. } if *actual == property
                ),
                "{property}: {error}"
            );
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_timeout_is_used() {
        let key = pipe_key();
        key.set(REGISTRY_IPC_TIMEOUT_MS, "1500");
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.ipc_timeout_ms, 1500);
        assert_eq!(
            loaded.config.ipc_timeout(),
            Some(Duration::from_millis(1500))
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_timeout_zero_disables() {
        let key = pipe_key();
        key.set(REGISTRY_IPC_TIMEOUT_MS, "0");
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.ipc_timeout_ms, 0);
        assert_eq!(loaded.config.ipc_timeout(), None);
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_timeout_invalid_is_im001() {
        for value in ["-1", "soon", ""] {
            let key = pipe_key();
            key.set(REGISTRY_IPC_TIMEOUT_MS, value);
            let error = load(&key).expect_err("invalid timeout");
            assert!(
                matches!(&error, ConfigError::InvalidIpcTimeout(actual) if actual == value),
                "{value}: {error}"
            );
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_timeout_alone_is_not_found_im002() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_IPC_TIMEOUT_MS, "1000");
        let error = load(&key).expect_err("no connection values");
        assert!(matches!(error, ConfigError::NotFound { .. }));
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn registry_setup_and_timeout_only_key_is_not_found_im002() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SETUP_SCHEMA, "schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, "provider.exe");
        key.set(REGISTRY_IPC_TIMEOUT_MS, "1000");
        let error = load(&key).expect_err("no connection values");
        assert!(matches!(error, ConfigError::NotFound { .. }));
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn registry_setup_values_load() {
        let key = pipe_key();
        key.set(REGISTRY_SETUP_SCHEMA, r"C:\setup\schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe");
        let loaded = load(&key).expect("load");
        assert_eq!(
            loaded.config.setup_schema,
            Some(PathBuf::from(r"C:\setup\schema.json"))
        );
        assert_eq!(
            loaded.config.setup_provider,
            Some(r"C:\setup\provider.exe".to_owned())
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_setup_values_absent_are_none() {
        let loaded = load(&pipe_key()).expect("load");
        assert_eq!(loaded.config.setup_schema, None);
        assert_eq!(loaded.config.setup_provider, None);
    }

    #[cfg(windows)]
    #[test]
    fn registry_missing_driver_key_is_not_found_im002() {
        let key = TestDriverKey::empty();
        let error = load(&key).expect_err("missing key");
        match &error {
            ConfigError::NotFound { key } => assert!(key.contains("flex-odbc"), "{key}"),
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn odbcinst_root_without_a_driver_key_is_not_found_im002() {
        let _key = TestDriverKey::empty();
        let error = DriverConfig::load().expect_err("no driver subkey");
        match &error {
            ConfigError::NotFound { key } => assert!(key.contains("flex-odbc"), "{key}"),
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn registry_unknown_values_are_ignored() {
        let key = pipe_key();
        key.set("IpcMode", "socket");
        key.set_u32("IpcModeDword", 7);
        key.set("TransportToken", "literal-secret");
        key.set("TransportTokenEnv", "FLEX_TOKEN");
        key.set("transport.type", "socket");
        let loaded = load(&key).expect("unknown values are ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn flex_odbc_config_is_ignored() {
        let key = TestDriverKey::empty();
        let temp = tempfile::tempdir().expect("tempdir");
        let file = temp.path().join("driver.properties");
        std::fs::write(
            &file,
            "implementation.cmd=env-sidecar.exe\nprotocol.type=protobuf\n",
        )
        .expect("write driver.properties");

        let previous = std::env::var_os("FLEX_ODBC_CONFIG");
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var("FLEX_ODBC_CONFIG", &file) };
        let result = load(&key);
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var("FLEX_ODBC_CONFIG", value),
                None => std::env::remove_var("FLEX_ODBC_CONFIG"),
            }
        }

        let error = result.expect_err("FLEX_ODBC_CONFIG is not a source");
        assert!(matches!(error, ConfigError::NotFound { .. }));
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn odbcinst_root_override_selects_the_hkcu_base() {
        let previous = std::env::var_os(ODBCINST_ROOT_ENV);
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var(ODBCINST_ROOT_ENV, r"\SOFTWARE\FlexOdbcTests\abc\") };
        let base = RegistryBase::production();
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var(ODBCINST_ROOT_ENV, value),
                None => std::env::remove_var(ODBCINST_ROOT_ENV),
            }
        }
        assert_eq!(base.hive, "HKCU");
        assert_eq!(base.path, r"SOFTWARE\FlexOdbcTests\abc");
        assert_eq!(base.root, platform::registry::Root::CurrentUser);
    }

    #[cfg(windows)]
    #[test]
    fn odbcinst_root_surrounding_backslashes_are_trimmed() {
        let previous = std::env::var_os(ODBCINST_ROOT_ENV);
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var(ODBCINST_ROOT_ENV, r"\\A\B\\") };
        let base = RegistryBase::production();
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var(ODBCINST_ROOT_ENV, value),
                None => std::env::remove_var(ODBCINST_ROOT_ENV),
            }
        }
        assert_eq!(base.path, r"A\B");
    }

    #[cfg(windows)]
    #[test]
    fn odbcinst_root_unset_uses_the_production_hklm_base() {
        let previous = std::env::var_os(ODBCINST_ROOT_ENV);
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::remove_var(ODBCINST_ROOT_ENV) };
        let base = RegistryBase::production();
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var(ODBCINST_ROOT_ENV, value),
                None => std::env::remove_var(ODBCINST_ROOT_ENV),
            }
        }
        assert_eq!(base.hive, "HKLM");
        assert_eq!(base.path, ODBCINST_INI);
        assert_eq!(base.root, platform::registry::Root::LocalMachine);
    }

    #[cfg(windows)]
    #[test]
    fn base_is_the_dll_directory() {
        let loaded = load(&pipe_key()).expect("load");
        assert_eq!(
            loaded.base,
            platform::current_module_dir().unwrap_or_default()
        );
    }

    #[cfg(windows)]
    #[test]
    fn missing_registry_value_names_the_property_and_key() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        let error = load(&key).expect_err("missing command");
        let message = error.to_string();
        assert!(message.contains("implementation.cmd"), "{message}");
        assert!(message.contains("HKCU\\"), "{message}");
        assert!(message.contains(key.path()), "{message}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_only_resolution_uses_no_property_file() {
        let loaded = load(&pipe_key()).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
    }

    #[cfg(windows)]
    #[test]
    fn invalid_transport_values_are_carried_through_unchanged() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "carrier-pigeon");
        key.set("IpcMode", "socket");

        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.protocol_type, "carrier-pigeon");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_mode_is_ignored() {
        let key = pipe_key();
        key.set_u32("IpcMode", 7);
        let loaded = load(&key).expect("a DWORD IpcMode is ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );

        key.set("IpcMode", "socket");
        let loaded = load(&key).expect("a string IpcMode is ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
    }

    #[cfg(windows)]
    #[test]
    fn test_key_is_removed_when_dropped() {
        let path = {
            let key = TestDriverKey::new();
            key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
            key.path().to_owned()
        };

        assert!(matches!(
            platform::registry::open(platform::registry::Root::CurrentUser, &path),
            Ok(None)
        ));
    }

    #[test]
    fn driver_identifier_prefers_the_explicit_value() {
        assert_eq!(
            select_driver_identifier(Some("Explicit Driver"), Some("DSN Driver")),
            Some("Explicit Driver")
        );
        assert_eq!(
            select_driver_identifier(None, Some("DSN Driver")),
            Some("DSN Driver")
        );
        assert_eq!(select_driver_identifier(None, None), None);
        assert_eq!(
            select_driver_identifier(Some("  "), Some(" DSN Driver ")),
            Some("DSN Driver")
        );
        assert_eq!(select_driver_identifier(Some(""), Some("  ")), None);
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_resolves_by_exact_description() {
        let key = TestDriverKey::new();
        let _driver = key.create_subkey("Sample Driver");

        let location =
            RegistryLocation::resolve(key.base(), Some("Sample Driver")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Sample Driver"));
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_resolves_by_registered_driver_path() {
        let key = TestDriverKey::new();
        let driver = key.create_subkey("Sample Driver");
        platform::registry::write_string(&driver, "Driver", r"C:\Drivers\Sample.dll")
            .expect("write Driver");

        let location =
            RegistryLocation::resolve(key.base(), Some("c:/drivers/sample.DLL")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Sample Driver"));
    }

    #[cfg(windows)]
    #[test]
    fn unknown_driver_and_missing_base_fall_back_to_flex_odbc() {
        let key = TestDriverKey::new();
        assert_eq!(
            RegistryLocation::resolve(key.base(), None)
                .expect("none")
                .path,
            key.base().subkey(DRIVER_NAME)
        );
        assert_eq!(
            RegistryLocation::resolve(key.base(), Some("Unknown Driver"))
                .expect("unknown")
                .path,
            key.base().subkey(DRIVER_NAME)
        );

        let missing = RegistryBase {
            root: platform::registry::Root::CurrentUser,
            hive: "HKCU",
            path: r"SOFTWARE\FlexOdbcTests\definitely-missing".to_owned(),
        };
        assert_eq!(
            RegistryLocation::resolve(&missing, Some(r"C:\Drivers\Missing.dll"))
                .expect("missing base")
                .path,
            missing.subkey(DRIVER_NAME)
        );
    }

    #[cfg(windows)]
    #[test]
    fn non_string_driver_value_is_skipped_during_path_matching() {
        let key = TestDriverKey::new();
        let bad = key.create_subkey("Aaa NonString");
        platform::registry::write_u32(&bad, "Driver", 7).expect("write dword");
        let good = key.create_subkey("Zzz Match");
        platform::registry::write_string(&good, "Driver", r"C:\Drivers\Match.dll")
            .expect("write Driver");

        let location =
            RegistryLocation::resolve(key.base(), Some(r"C:\Drivers\Match.dll")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Zzz Match"));
    }

    #[cfg(windows)]
    #[test]
    fn load_for_driver_reads_sidecar_and_setup_from_the_resolved_key() {
        let key = TestDriverKey::new();
        let driver = key.create_subkey("Sample Driver");
        for (name, value) in [
            (REGISTRY_SIDECAR_COMMAND, "sample-sidecar.exe"),
            (REGISTRY_PROTOCOL_TYPE, "protobuf"),
            (REGISTRY_SETUP_SCHEMA, r"C:\setup\schema.json"),
            (REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe"),
        ] {
            platform::registry::write_string(&driver, name, value).expect("write value");
        }

        let loaded = load_named(&key, "Sample Driver").expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sample-sidecar.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(
            loaded.config.setup_schema,
            Some(PathBuf::from(r"C:\setup\schema.json"))
        );
        assert_eq!(
            loaded.config.setup_provider,
            Some(r"C:\setup\provider.exe".to_owned())
        );
    }

    #[cfg(windows)]
    #[test]
    fn setup_only_values_do_not_satisfy_the_connection_config() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SETUP_SCHEMA, "schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, "provider.exe");
        assert!(matches!(load(&key), Err(ConfigError::NotFound { .. })));
    }

    #[cfg(windows)]
    #[test]
    fn registry_typed_required_value_classifies_as_im001() {
        let key = TestDriverKey::new();
        key.set_u32(REGISTRY_SIDECAR_COMMAND, 7);
        let error = load(&key).expect_err("non-string");
        assert!(matches!(error, ConfigError::RegistryType { .. }));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_only_complete_entry_has_no_failure() {
        let loaded = load(&pipe_key()).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
    }
}
