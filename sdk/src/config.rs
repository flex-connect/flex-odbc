//! Driver configuration: discovery, the registry driver entry, and parsing.
//!
//! The property-file format is a small `key=value` subset: `#` comments,
//! surrounding whitespace trimmed, last duplicate wins. There are no escapes,
//! `:` separators, or continuations.
//!
//! Discovery order (highest precedence first):
//! 1. `FLEX_ODBC_CONFIG` (test/deployment override; when set, this exact file
//!    must exist and be readable)
//! 2. the resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key (64-bit
//!    view), with the `SidecarCommand`, `ProtocolType`, `SetupSchema`, and
//!    `SetupProvider` values. The subkey follows the
//!    driver identifier: an explicit `lpszDriver` or `DRIVER=` value, or a
//!    resolved DSN's `Driver=` value; a DLL path matches the entry whose
//!    `Driver` value is that path; otherwise `flex-odbc`.
//! 3. `<dll dir>\config\driver.properties`
//! 4. `<dll dir>\driver.properties`
//!
//! A present driver key that omits a value falls through to the property file
//! for that value. Only `HKLM` is read: `SidecarCommand` names an executable, so
//! a user-writable `HKCU` value would be an execution path. The setup values
//! are raw: the setup/provider phase validates them.
//!
//! The process current directory is deliberately not searched: the DLL is
//! loaded into arbitrary host applications, and a document folder should never
//! be able to supply the driver's configuration.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::ConfigError;
use crate::platform;
use crate::secret::Secret;
use crate::transport::TransportEndpoint;

pub const CONFIG_FILE: &str = "driver.properties";
pub const CONFIG_PATH_ENV: &str = "FLEX_ODBC_CONFIG";

/// Driver name registered by a setup DLL or installer. The registry driver
/// entry lives under `ODBCINST.INI\<DRIVER_NAME>`.
pub const DRIVER_NAME: &str = "flex-odbc";

pub const REGISTRY_SIDECAR_COMMAND: &str = "SidecarCommand";
pub const REGISTRY_PROTOCOL_TYPE: &str = "ProtocolType";
pub const REGISTRY_SETUP_SCHEMA: &str = "SetupSchema";
pub const REGISTRY_SETUP_PROVIDER: &str = "SetupProvider";

pub const PROPERTY_SETUP_SCHEMA: &str = "setup.schema";
pub const PROPERTY_SETUP_PROVIDER: &str = "setup.provider";
pub const PROPERTY_TRANSPORT_TYPE: &str = "transport.type";
pub const PROPERTY_TRANSPORT_ENDPOINT: &str = "transport.endpoint";
pub const PROPERTY_TRANSPORT_TLS_CA: &str = "transport.tls.ca";
pub const PROPERTY_TRANSPORT_TLS_CERT: &str = "transport.tls.cert";
pub const PROPERTY_TRANSPORT_TLS_KEY: &str = "transport.tls.key";
pub const PROPERTY_TRANSPORT_TLS_SERVER_NAME: &str = "transport.tls.server_name";
pub const PROPERTY_TRANSPORT_TOKEN: &str = "transport.token";
pub const PROPERTY_TRANSPORT_TOKEN_FILE: &str = "transport.token.file";
pub const PROPERTY_TRANSPORT_TOKEN_ENV: &str = "transport.token.env";

/// The authentication keys, in the order they are documented. Each is
/// property-file only and valid only with `transport.type=grpc`.
pub const TRANSPORT_AUTH_PROPERTIES: [&str; 7] = [
    PROPERTY_TRANSPORT_TLS_CA,
    PROPERTY_TRANSPORT_TLS_CERT,
    PROPERTY_TRANSPORT_TLS_KEY,
    PROPERTY_TRANSPORT_TLS_SERVER_NAME,
    PROPERTY_TRANSPORT_TOKEN,
    PROPERTY_TRANSPORT_TOKEN_FILE,
    PROPERTY_TRANSPORT_TOKEN_ENV,
];

/// The `ODBCINST.INI` base key, in production under `HKLM`.
const ODBCINST_INI: &str = r"SOFTWARE\ODBC\ODBCINST.INI";

/// Per-request deadline used when `ipc.timeout.ms` is not configured.
pub const DEFAULT_IPC_TIMEOUT_MS: u64 = 30_000;

/// The selected message channel. `transport.type` is property-file only and
/// absent or empty means `Pipe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportType {
    /// A local sidecar process over anonymous pipes.
    Pipe,
    /// A remote endpoint over TLS.
    Grpc,
}

/// The raw gRPC authentication keys from the property file.
///
/// Resolution into TLS material and a token happens at
/// `SQLAllocHandle(ENV)`, because a file or environment value is read once
/// then (ADR 0008 decision 2). Empty values are absent and never stored.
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
    /// Token file path.
    pub token_file: Option<PathBuf>,
    /// Name of the environment variable holding the token.
    pub token_env: Option<String>,
    /// Literal token value.
    pub token: Option<Secret<String>>,
}

/// The highest-precedence configured token source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    File,
    Env,
    Literal,
}

impl GrpcAuthKeys {
    /// The highest-precedence non-empty token source, without resolving it.
    pub fn token_source(&self) -> Option<TokenSource> {
        if self.token_file.is_some() {
            Some(TokenSource::File)
        } else if self.token_env.is_some() {
            Some(TokenSource::Env)
        } else if self.token.is_some() {
            Some(TokenSource::Literal)
        } else {
            None
        }
    }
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
    /// Raw gRPC authentication keys; empty for `Pipe`.
    pub grpc_auth: GrpcAuthKeys,
    /// Per-request deadline in milliseconds; `0` disables it.
    pub ipc_timeout_ms: u64,
    /// Raw `SetupSchema` registry value or `setup.schema` property file value.
    pub setup_schema: Option<PathBuf>,
    /// Raw `SetupProvider` registry value or `setup.provider` property file
    /// value.
    pub setup_provider: Option<String>,
}

impl DriverConfig {
    /// The per-request deadline, or `None` when `ipc.timeout.ms=0`.
    pub fn ipc_timeout(&self) -> Option<Duration> {
        (self.ipc_timeout_ms != 0).then(|| Duration::from_millis(self.ipc_timeout_ms))
    }

    /// Resolve the endpoint classification, credentials, and TLS/token
    /// material. `base` is the directory of the property file that was
    /// consulted (or the DLL directory for a registry-only configuration);
    /// relative material paths resolve against it.
    #[cfg(feature = "grpc")]
    pub fn grpc_client_plan(
        &self,
        base: &Path,
    ) -> Result<crate::transport::GrpcClientPlan, ConfigError> {
        crate::transport::build_grpc_client_plan(self, base)
    }
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: DriverConfig,
    /// Path relative sidecar commands resolve against first: the property file
    /// that was consulted, or the DLL directory when only the registry supplied
    /// values.
    pub path: PathBuf,
}

/// The resolved `ODBCINST.INI` driver entry to read.
///
/// Production resolves `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` from the
/// driver identifier. Tests inject `HKCU` and a throwaway base with a
/// `flex-odbc` subkey.
#[derive(Debug, Clone)]
struct RegistryLocation {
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
struct RegistryBase {
    #[cfg(windows)]
    root: platform::registry::Root,
    hive: &'static str,
    path: String,
}

impl RegistryBase {
    fn production() -> Self {
        #[cfg(windows)]
        {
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

/// Registry values read from the driver entry. Each is optional because a
/// partial key falls through to the property file.
#[derive(Debug, Default, Clone)]
struct RegistryValues {
    sidecar_command: Option<String>,
    protocol_type: Option<String>,
    setup_schema: Option<String>,
    setup_provider: Option<String>,
}

impl RegistryValues {
    /// Whether the key supplies any connection configuration. Setup-only
    /// values do not count: they must not turn an otherwise empty key into a
    /// usable configuration.
    fn has_any_value(&self) -> bool {
        [&self.sidecar_command, &self.protocol_type]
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
        if let Some(result) = load_env_override() {
            return result;
        }
        let registry = RegistryLocation::resolve(base, identifier)?;
        Self::load_with(&registry, &file_candidates())
    }

    fn load_with(
        registry: &RegistryLocation,
        candidates: &[PathBuf],
    ) -> Result<LoadedConfig, ConfigError> {
        // An explicitly selected configuration must be the one that is used: a
        // typo in FLEX_ODBC_CONFIG is an error, not a reason to load another
        // file, and it overrides the registry.
        if let Some(result) = load_env_override() {
            return result;
        }

        let registry_values = read_registry(registry)?;
        let file = read_first_existing(candidates)?;
        if !registry_values.has_any_value() && file.is_none() {
            return Err(ConfigError::NotFound {
                searched: candidates.to_vec(),
            });
        }

        let properties = file.as_ref().map(|(_, text)| parse_properties(text));
        let config = Self::resolve(&registry_values, properties.as_ref()).map_err(|error| {
            // Name both places that were checked so a user can find the gap.
            match error {
                ConfigError::MissingProperty(property) => ConfigError::MissingPropertyFromSources {
                    property,
                    registry: registry.display(),
                    files: candidates.to_vec(),
                },
                other => other,
            }
        })?;
        let path = file
            .map(|(path, _)| path)
            .unwrap_or_else(default_config_path);
        Ok(LoadedConfig { config, path })
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let properties = parse_properties(text);
        Self::resolve(&RegistryValues::default(), Some(&properties))
    }

    /// Merge the registry values over the property file. Registry values win
    /// per key; `ipc.timeout.ms` has no registry value and comes from the file.
    fn resolve(
        registry: &RegistryValues,
        properties: Option<&HashMap<String, String>>,
    ) -> Result<Self, ConfigError> {
        let file_value = |key: &str| {
            properties
                .and_then(|properties| properties.get(key))
                .map(String::as_str)
                .filter(|value| !value.is_empty())
        };
        fn registry_value(value: &Option<String>) -> Option<&str> {
            value.as_deref().filter(|value| !value.is_empty())
        }

        let required = |registry_value: Option<&str>, key: &'static str| {
            registry_value
                .or_else(|| file_value(key))
                .map(str::to_owned)
                .ok_or(ConfigError::MissingProperty(key))
        };

        let transport_type = match file_value(PROPERTY_TRANSPORT_TYPE) {
            Some(value) if value.eq_ignore_ascii_case("pipe") => TransportType::Pipe,
            Some(value) if value.eq_ignore_ascii_case("grpc") => TransportType::Grpc,
            Some(value) => return Err(ConfigError::InvalidTransportType(value.to_owned())),
            None => TransportType::Pipe,
        };

        let inapplicable = |property: &'static str, value: String| {
            ConfigError::InapplicableTransportProperty { property, value }
        };

        let ipc_timeout_ms =
            match properties.and_then(|properties| properties.get("ipc.timeout.ms")) {
                None => DEFAULT_IPC_TIMEOUT_MS,
                Some(value) => value
                    .parse::<u64>()
                    .map_err(|_| ConfigError::InvalidIpcTimeout(value.to_owned()))?,
            };

        let grpc_auth = GrpcAuthKeys {
            ca: file_value(PROPERTY_TRANSPORT_TLS_CA).map(PathBuf::from),
            cert: file_value(PROPERTY_TRANSPORT_TLS_CERT).map(PathBuf::from),
            key: file_value(PROPERTY_TRANSPORT_TLS_KEY).map(PathBuf::from),
            server_name: file_value(PROPERTY_TRANSPORT_TLS_SERVER_NAME).map(str::to_owned),
            token_file: file_value(PROPERTY_TRANSPORT_TOKEN_FILE).map(PathBuf::from),
            token_env: file_value(PROPERTY_TRANSPORT_TOKEN_ENV).map(str::to_owned),
            token: file_value(PROPERTY_TRANSPORT_TOKEN).map(|value| Secret::new(value.to_owned())),
        };

        let (implementation_cmd, protocol_type, transport_endpoint) = match transport_type {
            TransportType::Pipe => {
                if let Some(endpoint) = file_value(PROPERTY_TRANSPORT_ENDPOINT) {
                    return Err(inapplicable(
                        PROPERTY_TRANSPORT_ENDPOINT,
                        endpoint.to_owned(),
                    ));
                }
                for property in TRANSPORT_AUTH_PROPERTIES {
                    if let Some(value) = file_value(property) {
                        // A literal token is secret material and must not be
                        // copied into the error.
                        let value = if property == PROPERTY_TRANSPORT_TOKEN {
                            "***".to_owned()
                        } else {
                            value.to_owned()
                        };
                        return Err(inapplicable(property, value));
                    }
                }
                let command = required(
                    registry_value(&registry.sidecar_command),
                    "implementation.cmd",
                )?;
                let protocol = required(registry_value(&registry.protocol_type), "protocol.type")?;
                (Some(command), protocol, None)
            }
            TransportType::Grpc => {
                let protocol = required(registry_value(&registry.protocol_type), "protocol.type")?;
                let endpoint = file_value(PROPERTY_TRANSPORT_ENDPOINT)
                    .map(str::to_owned)
                    .ok_or(ConfigError::MissingProperty(PROPERTY_TRANSPORT_ENDPOINT))?;
                let endpoint = TransportEndpoint::parse(&endpoint)?;
                if grpc_auth.cert.is_some() != grpc_auth.key.is_some() {
                    return Err(ConfigError::IncompleteTlsIdentity);
                }
                if let Some(command) = registry_value(&registry.sidecar_command)
                    .or_else(|| file_value("implementation.cmd"))
                {
                    return Err(inapplicable("implementation.cmd", command.to_owned()));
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
            setup_schema: registry_value(&registry.setup_schema)
                .or_else(|| file_value(PROPERTY_SETUP_SCHEMA))
                .map(PathBuf::from),
            setup_provider: registry_value(&registry.setup_provider)
                .or_else(|| file_value(PROPERTY_SETUP_PROVIDER))
                .map(str::to_owned),
        })
    }
}

/// The `FLEX_ODBC_CONFIG` early return, shared by both load paths.
fn load_env_override() -> Option<Result<LoadedConfig, ConfigError>> {
    let value = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty())?;
    let path = PathBuf::from(value);
    let result = read_text(&path)
        .and_then(|text| DriverConfig::parse(&text).map(|config| LoadedConfig { config, path }));
    Some(result)
}

fn parse_properties(text: &str) -> HashMap<String, String> {
    // Tolerate a UTF-8 BOM from files saved by Windows editors.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut properties = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        properties.insert(key.trim().to_owned(), value.trim().to_owned());
    }
    properties
}

/// Every location that will be checked, in order.
pub fn config_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(path));
    }

    candidates.extend(file_candidates());
    candidates
}

/// The property-file candidates used when `FLEX_ODBC_CONFIG` is unset.
fn file_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = platform::current_module_dir() {
        candidates.push(dir.join("config").join(CONFIG_FILE));
        candidates.push(dir.join(CONFIG_FILE));
    }
    candidates
}

/// Base directory for a relative sidecar command when only the registry
/// supplies configuration.
fn default_config_path() -> PathBuf {
    platform::current_module_dir()
        .map(|dir| dir.join(CONFIG_FILE))
        .unwrap_or_default()
}

fn read_first_existing(candidates: &[PathBuf]) -> Result<Option<(PathBuf, String)>, ConfigError> {
    for path in candidates {
        if path.is_file() {
            return Ok(Some((path.clone(), read_text(path)?)));
        }
    }
    Ok(None)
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
        setup_schema: read(REGISTRY_SETUP_SCHEMA)?,
        setup_provider: read(REGISTRY_SETUP_PROVIDER)?,
    })
}

#[cfg(not(windows))]
fn read_registry(_location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    Ok(RegistryValues::default())
}

fn read_text(path: &Path) -> Result<String, ConfigError> {
    let bytes = std::fs::read(path).map_err(|source| ConfigError::Io {
        path: path.to_owned(),
        source,
    })?;
    Ok(decode_text(&bytes))
}

/// Decode `driver.properties` bytes.
///
/// Windows editors and PowerShell redirection produce UTF-16 files, and older
/// tools may write the legacy ANSI code page, so BOMs are honoured and anything
/// that is not valid UTF-8 is decoded with the active ANSI code page.
fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, u16::from_be_bytes);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => platform::decode_ansi(bytes),
    }
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| unit([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "implementation.cmd=./sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n";

    /// Clears `FLEX_ODBC_CONFIG`, which is process-global. Tests run with
    /// `--test-threads=1`, and the guard stops a failing test from leaking the
    /// variable into the next one.
    struct EnvGuard;

    impl EnvGuard {
        fn clear() -> Self {
            // SAFETY: configuration tests are serialized by --test-threads=1.
            unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
            Self
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
        }
    }

    /// A throwaway `HKCU\SOFTWARE\FlexOdbcTests\...` ODBCINST.INI-style base.
    /// It is removed on drop, so a failed assertion still cleans up.
    #[cfg(windows)]
    struct TestKey {
        base: RegistryBase,
        location: RegistryLocation,
        path: String,
        key: Option<platform::registry::Key>,
    }

    #[cfg(windows)]
    impl TestKey {
        fn create() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let base_path = format!(
                r"SOFTWARE\FlexOdbcTests\test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let base = RegistryBase {
                root: platform::registry::Root::CurrentUser,
                hive: "HKCU",
                path: base_path,
            };
            let path = base.subkey(DRIVER_NAME);
            let key = platform::registry::create(base.root, &path).expect(
                "create the HKCU test key; the test needs permission to create keys under \
                 HKCU\\SOFTWARE\\FlexOdbcTests",
            );
            Self {
                location: RegistryLocation {
                    root: platform::registry::Root::CurrentUser,
                    hive: "HKCU",
                    path: path.clone(),
                },
                base,
                path,
                key: Some(key),
            }
        }

        fn base(&self) -> &RegistryBase {
            &self.base
        }

        fn set(&self, name: &str, value: &str) {
            let key = self.key.as_ref().expect("the test key is open");
            platform::registry::write_string(key, name, value)
                .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
        }

        fn create_subkey(&self, name: &str) -> platform::registry::Key {
            let path = self.base.subkey(name);
            platform::registry::create(self.base.root, &path)
                .unwrap_or_else(|code| panic!("create subkey {name}: Windows error {code}"))
        }

        fn location(&self) -> &RegistryLocation {
            &self.location
        }
    }

    #[cfg(windows)]
    impl Drop for TestKey {
        fn drop(&mut self) {
            // Close the writable handle first, then delete the tree. The delete
            // is idempotent, so a key already removed by the tree call is fine.
            self.key.take();
            let _ = platform::registry::delete(self.base.root, &self.base.path);
        }
    }

    #[cfg(windows)]
    fn write_properties(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join(CONFIG_FILE);
        std::fs::write(&path, text).expect("write driver.properties");
        path
    }

    #[test]
    fn parses_the_minimal_format() {
        let config = DriverConfig::parse(VALID).expect("parse");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("./sidecar.exe"));
        assert_eq!(config.protocol_type, "protobuf");
        assert_eq!(config.transport_endpoint, None);
        assert_eq!(config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
        assert_eq!(
            config.ipc_timeout(),
            Some(Duration::from_millis(DEFAULT_IPC_TIMEOUT_MS))
        );
    }

    #[test]
    fn configured_timeout_is_used() {
        let text = format!("{VALID}ipc.timeout.ms=1500\n");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.ipc_timeout_ms, 1500);
        assert_eq!(config.ipc_timeout(), Some(Duration::from_millis(1500)));
    }

    #[test]
    fn zero_timeout_disables_the_deadline() {
        let text = format!("{VALID}ipc.timeout.ms=0\n");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.ipc_timeout_ms, 0);
        assert_eq!(config.ipc_timeout(), None);
    }

    #[test]
    fn negative_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=-1\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value == "-1"
        ));
    }

    #[test]
    fn non_numeric_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=soon\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value == "soon"
        ));
    }

    #[test]
    fn empty_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value.is_empty()
        ));
    }

    #[test]
    fn trims_and_skips_comments_and_blank_lines() {
        let text = "\u{feff}# comment\r\n\r\n  implementation.cmd  =  C:\\a b\\sidecar.exe  \r\n\
                    protocol.type=protobuf\r\n   # another\r\nipc.mode=pipe\r\n";
        let config = DriverConfig::parse(text).expect("parse");
        assert_eq!(
            config.implementation_cmd.as_deref(),
            Some(r"C:\a b\sidecar.exe")
        );
    }

    #[test]
    fn splits_on_the_first_equals_only() {
        let text = "implementation.cmd=a=b\nprotocol.type=protobuf\nipc.mode=pipe\n";
        let config = DriverConfig::parse(text).expect("parse");
        assert_eq!(config.implementation_cmd.as_deref(), Some("a=b"));
    }

    #[test]
    fn last_duplicate_wins() {
        let text = "implementation.cmd=first\nimplementation.cmd=second\n\
                    protocol.type=protobuf\nipc.mode=pipe\n";
        assert_eq!(
            DriverConfig::parse(text)
                .expect("parse")
                .implementation_cmd
                .as_deref(),
            Some("second")
        );
    }

    #[test]
    fn missing_required_key_is_an_error() {
        let text = "implementation.cmd=./sidecar.exe\nipc.mode=pipe\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("protocol.type"))
        ));
    }

    #[test]
    fn empty_value_counts_as_missing() {
        let text = "implementation.cmd=\nprotocol.type=protobuf\nipc.mode=pipe\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("implementation.cmd"))
        ));
    }

    const GRPC: &str =
        "transport.type=grpc\ntransport.endpoint=https://host:443\nprotocol.type=protobuf\n";

    #[test]
    fn absent_transport_type_defaults_to_pipe() {
        let config = DriverConfig::parse(VALID).expect("parse");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("./sidecar.exe"));
        assert_eq!(config.transport_endpoint, None);
    }

    #[test]
    fn empty_transport_type_defaults_to_pipe() {
        let text = format!("transport.type=\n{VALID}");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("./sidecar.exe"));
        assert_eq!(config.transport_endpoint, None);
    }

    #[test]
    fn explicit_pipe_transport_parses() {
        let text = format!("transport.type=pipe\n{VALID}");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("./sidecar.exe"));
        assert_eq!(config.transport_endpoint, None);
    }

    #[test]
    fn transport_selector_is_case_insensitive() {
        let pipe = DriverConfig::parse(&format!("transport.type=PIPE\n{VALID}")).expect("pipe");
        assert_eq!(pipe.transport_type, TransportType::Pipe);

        let grpc = DriverConfig::parse(
            "transport.type=GRPC\ntransport.endpoint=https://host:443\nprotocol.type=protobuf\n",
        )
        .expect("grpc");
        assert_eq!(grpc.transport_type, TransportType::Grpc);
    }

    #[test]
    fn unknown_transport_selector_is_an_error_im001() {
        let text = format!("transport.type=socket\n{VALID}");
        let error = DriverConfig::parse(&text).expect_err("invalid selector");
        assert!(matches!(
            &error,
            ConfigError::InvalidTransportType(value) if value == "socket"
        ));
        assert!(error.to_string().contains("socket"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[test]
    fn grpc_parses_with_endpoint_and_protocol_only() {
        let config = DriverConfig::parse(GRPC).expect("parse");
        assert_eq!(config.transport_type, TransportType::Grpc);
        assert_eq!(config.implementation_cmd, None);
        assert_eq!(
            config.transport_endpoint,
            Some(crate::transport::TransportEndpoint::parse("https://host:443").expect("parse"))
        );
        assert_eq!(config.protocol_type, "protobuf");
        assert_eq!(config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
    }

    #[test]
    fn grpc_without_endpoint_is_missing_transport_endpoint() {
        for text in [
            "transport.type=grpc\nprotocol.type=protobuf\n",
            "transport.type=grpc\ntransport.endpoint=\nprotocol.type=protobuf\n",
        ] {
            assert!(matches!(
                DriverConfig::parse(text),
                Err(ConfigError::MissingProperty("transport.endpoint"))
            ));
        }
    }

    #[test]
    fn grpc_with_implementation_cmd_is_rejected_im001() {
        let text = format!("{GRPC}implementation.cmd=sidecar.exe\n");
        let error = DriverConfig::parse(&text).expect_err("inapplicable command");
        match &error {
            ConfigError::InapplicableTransportProperty { property, value } => {
                assert_eq!(*property, "implementation.cmd");
                assert_eq!(value, "sidecar.exe");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert!(error.to_string().contains("implementation.cmd"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[test]
    fn grpc_with_ipc_mode_is_ignored() {
        let text = format!("{GRPC}ipc.mode=pipe\n");
        let config = DriverConfig::parse(&text).expect("ignored ipc.mode");
        assert_eq!(config.transport_type, TransportType::Grpc);
        assert_eq!(config.implementation_cmd, None);
        assert_eq!(
            config.transport_endpoint,
            Some(crate::transport::TransportEndpoint::parse("https://host:443").expect("parse"))
        );
        assert_eq!(config.protocol_type, "protobuf");
    }

    #[test]
    fn pipe_with_transport_endpoint_is_rejected_im001() {
        let text = format!("{VALID}transport.endpoint=https://host:443\n");
        let error = DriverConfig::parse(&text).expect_err("inapplicable endpoint");
        match &error {
            ConfigError::InapplicableTransportProperty { property, value } => {
                assert_eq!(*property, "transport.endpoint");
                assert_eq!(value, "https://host:443");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert!(error.to_string().contains("transport.endpoint"), "{error}");
        assert_eq!(error.sql_state(), "IM001");

        // Empty counts as absent.
        let config =
            DriverConfig::parse(&format!("{VALID}transport.endpoint=\n")).expect("empty endpoint");
        assert_eq!(config.transport_endpoint, None);
    }

    #[test]
    fn pipe_still_requires_implementation_cmd() {
        let text = "transport.type=pipe\nprotocol.type=protobuf\nipc.mode=pipe\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("implementation.cmd"))
        ));
    }

    #[test]
    fn pipe_ipc_mode_socket_is_ignored_and_still_selects_pipe() {
        let text = "transport.type=pipe\nimplementation.cmd=sidecar.exe\n\
                    protocol.type=protobuf\nipc.mode=socket\n";
        let config = DriverConfig::parse(text).expect("ignored ipc.mode");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("sidecar.exe"));
        assert_eq!(config.protocol_type, "protobuf");
    }

    #[test]
    fn pipe_without_ipc_mode_loads() {
        let text = "implementation.cmd=sidecar.exe\nprotocol.type=protobuf\n";
        let config = DriverConfig::parse(text).expect("minimal pipe config");
        assert_eq!(config.transport_type, TransportType::Pipe);
        assert_eq!(config.implementation_cmd.as_deref(), Some("sidecar.exe"));
        assert_eq!(config.protocol_type, "protobuf");
    }

    #[test]
    fn grpc_still_requires_protocol_type() {
        let text = "transport.type=grpc\ntransport.endpoint=https://host:443\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("protocol.type"))
        ));
    }

    const GRPC_WITH_AUTH: &str =
        "transport.type=grpc\ntransport.endpoint=https://host:443\nprotocol.type=protobuf\n";

    #[test]
    fn each_auth_key_is_inapplicable_to_pipe() {
        for (key, value) in [
            (PROPERTY_TRANSPORT_TLS_CA, "ca.pem"),
            (PROPERTY_TRANSPORT_TLS_CERT, "cert.pem"),
            (PROPERTY_TRANSPORT_TLS_KEY, "key.pem"),
            (PROPERTY_TRANSPORT_TLS_SERVER_NAME, "server.example"),
            (PROPERTY_TRANSPORT_TOKEN, "literal-secret"),
            (PROPERTY_TRANSPORT_TOKEN_FILE, "token"),
            (PROPERTY_TRANSPORT_TOKEN_ENV, "FLEX_TOKEN"),
        ] {
            let text = format!("{VALID}{key}={value}\n");
            let error = DriverConfig::parse(&text).expect_err("inapplicable auth key");
            match &error {
                ConfigError::InapplicableTransportProperty { property, .. } => {
                    assert_eq!(*property, key);
                }
                other => panic!("unexpected error for {key}: {other}"),
            }
            assert_eq!(error.sql_state(), "IM001");
            assert!(!error.to_string().contains("literal-secret"), "{error}");

            let empty = format!("{VALID}{key}=\n");
            DriverConfig::parse(&empty).expect("an empty value counts as absent");
        }
    }

    #[test]
    fn tls_cert_and_key_must_be_set_together() {
        for text in [
            format!("{GRPC_WITH_AUTH}transport.tls.cert=cert.pem\n"),
            format!("{GRPC_WITH_AUTH}transport.tls.key=key.pem\n"),
        ] {
            let error = DriverConfig::parse(&text).expect_err("incomplete identity");
            assert!(matches!(error, ConfigError::IncompleteTlsIdentity));
            assert_eq!(error.sql_state(), "IM001");
        }

        let both =
            format!("{GRPC_WITH_AUTH}transport.tls.cert=cert.pem\ntransport.tls.key=key.pem\n");
        let config = DriverConfig::parse(&both).expect("cert and key together");
        assert_eq!(config.grpc_auth.cert, Some(PathBuf::from("cert.pem")));
        assert_eq!(config.grpc_auth.key, Some(PathBuf::from("key.pem")));

        DriverConfig::parse(GRPC_WITH_AUTH).expect("neither");
    }

    #[test]
    fn auth_values_empty_count_as_absent() {
        let text = format!(
            "{GRPC_WITH_AUTH}transport.tls.ca=\ntransport.tls.cert=\ntransport.tls.key=\n\
             transport.tls.server_name=\ntransport.token=\ntransport.token.file=\n\
             transport.token.env=\n"
        );
        let config = DriverConfig::parse(&text).expect("empty auth values");
        assert_eq!(config.grpc_auth, GrpcAuthKeys::default());
        assert_eq!(config.grpc_auth.token_source(), None);
    }

    #[test]
    fn driver_config_debug_redacts_the_token() {
        let text = format!("{GRPC_WITH_AUTH}transport.token=top-secret-token\n");
        let config = DriverConfig::parse(&text).expect("parse");
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("top-secret-token"), "{rendered}");
        assert!(rendered.contains("Secret(***)"), "{rendered}");
    }

    #[test]
    fn token_precedence_selects_the_highest_source() {
        let all = format!(
            "{GRPC_WITH_AUTH}transport.token.file=token\ntransport.token.env=FLEX_TOKEN\n\
             transport.token=literal\n"
        );
        assert_eq!(
            DriverConfig::parse(&all)
                .expect("all")
                .grpc_auth
                .token_source(),
            Some(TokenSource::File)
        );

        let file_and_literal =
            format!("{GRPC_WITH_AUTH}transport.token.file=token\ntransport.token=literal\n");
        assert_eq!(
            DriverConfig::parse(&file_and_literal)
                .expect("file and literal")
                .grpc_auth
                .token_source(),
            Some(TokenSource::File)
        );

        let env_and_literal =
            format!("{GRPC_WITH_AUTH}transport.token.env=FLEX_TOKEN\ntransport.token=literal\n");
        assert_eq!(
            DriverConfig::parse(&env_and_literal)
                .expect("env and literal")
                .grpc_auth
                .token_source(),
            Some(TokenSource::Env)
        );

        assert_eq!(
            DriverConfig::parse(GRPC_WITH_AUTH)
                .expect("none")
                .grpc_auth
                .token_source(),
            None
        );
    }

    #[test]
    fn env_override_is_the_first_candidate_and_required() {
        // SAFETY: single-threaded test with a unique variable name.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, r"C:\injected\driver.properties") };
        let candidates = config_candidates();
        assert_eq!(
            candidates.first().map(PathBuf::as_path),
            Some(std::path::Path::new(r"C:\injected\driver.properties"))
        );

        // A configured-but-missing file must not fall through to another
        // candidate.
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        // SAFETY: as above.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &missing) };
        assert!(matches!(DriverConfig::load(), Err(ConfigError::Io { .. })));

        // SAFETY: as above.
        unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
    }

    #[test]
    fn decodes_utf16_and_utf8_bom_text() {
        let text = "implementation.cmd=./sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n";

        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend_from_slice(text.as_bytes());
        assert_eq!(decode_text(&utf8), text);

        let mut utf16_le = vec![0xFF, 0xFE];
        utf16_le.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode_text(&utf16_le), text);

        let mut utf16_be = vec![0xFE, 0xFF];
        utf16_be.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(decode_text(&utf16_be), text);

        assert_eq!(decode_text(text.as_bytes()), text);
    }

    #[cfg(windows)]
    #[test]
    fn registry_only_resolution_uses_no_property_file() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, r"C:\sidecars\mock.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some(r"C:\sidecars\mock.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(loaded.config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
    }

    #[cfg(windows)]
    #[test]
    fn registry_values_take_precedence_over_driver_properties() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=file-sidecar.exe\nprotocol.type=file-protocol\n\
             ipc.mode=file-ipc\nipc.timeout.ms=1234\n",
        );

        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("registry-sidecar.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
        // `ipc.timeout.ms` stays file-only even when the registry wins the rest.
        assert_eq!(loaded.config.ipc_timeout_ms, 1234);
    }

    #[cfg(windows)]
    #[test]
    fn flex_odbc_config_still_wins_and_is_strict() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=env-sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n",
        );
        // SAFETY: configuration tests are serialized by --test-threads=1.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &file) };

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("env-sidecar.exe")
        );
        assert_eq!(loaded.path, file);

        // A configured-but-missing file is an error even with a complete
        // registry entry: the registry is not a fallback for a typo.
        let missing = dir.path().join("missing.properties");
        // SAFETY: as above.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &missing) };
        assert!(matches!(
            DriverConfig::load_with(key.location(), &[]),
            Err(ConfigError::Io { .. })
        ));
    }

    #[cfg(windows)]
    #[test]
    fn partial_registry_falls_through_to_driver_properties() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=file-sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n",
        );

        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("registry-sidecar.exe")
        );
        assert_eq!(loaded.config.protocol_type, "protobuf");
    }

    #[cfg(windows)]
    #[test]
    fn partial_registry_without_a_file_reports_the_missing_property() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let candidate = dir.path().join(CONFIG_FILE);
        let error = DriverConfig::load_with(key.location(), std::slice::from_ref(&candidate))
            .expect_err("missing");
        match &error {
            ConfigError::MissingPropertyFromSources {
                property,
                registry,
                files,
            } => {
                assert_eq!(*property, "protocol.type");
                assert!(registry.starts_with("HKCU\\"), "{registry}");
                assert_eq!(files, &[candidate]);
            }
            other => panic!("unexpected error: {other}"),
        }
        let message = error.to_string();
        assert!(message.contains("protocol.type"), "{message}");
        assert!(message.contains("HKCU\\"), "{message}");
    }

    #[cfg(windows)]
    #[test]
    fn invalid_transport_values_are_carried_through_unchanged() {
        // `alloc_env` rejects these after the load, exactly as it does for
        // values from driver.properties; the resolver must not normalize or
        // drop them.
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "carrier-pigeon");
        // `IpcMode` is an unknown key now, so it is never read or carried.
        key.set("IpcMode", "socket");

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(loaded.config.protocol_type, "carrier-pigeon");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
    }

    #[cfg(windows)]
    #[test]
    fn registry_sidecar_command_with_file_grpc_is_rejected_im001() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(dir.path(), GRPC);

        let error = DriverConfig::load_with(key.location(), &[file]).expect_err("inapplicable");
        match &error {
            ConfigError::InapplicableTransportProperty { property, value } => {
                assert_eq!(*property, "implementation.cmd");
                assert_eq!(value, "registry-sidecar.exe");
            }
            other => panic!("unexpected error: {other}"),
        }
        assert!(error.to_string().contains("implementation.cmd"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_mode_is_ignored() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        platform::registry::write_u32(
            key.key.as_ref().expect("the test key is open"),
            "IpcMode",
            7,
        )
        .expect("write dword");

        let loaded =
            DriverConfig::load_with(key.location(), &[]).expect("a DWORD IpcMode is ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );

        key.set("IpcMode", "socket");
        let loaded =
            DriverConfig::load_with(key.location(), &[]).expect("a string IpcMode is ignored");
        assert_eq!(loaded.config.transport_type, TransportType::Pipe);
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_ipc_mode_alone_is_not_a_connection_config() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set("IpcMode", "pipe");

        let error = DriverConfig::load_with(key.location(), &[]).expect_err("no connection config");
        assert!(matches!(error, ConfigError::NotFound { .. }));
        assert_eq!(error.sql_state(), "IM002");

        // A property file still supplies the missing keys.
        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=file-sidecar.exe\nprotocol.type=protobuf\n",
        );
        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("fall through");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("file-sidecar.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn test_key_is_removed_when_dropped() {
        let path = {
            let key = TestKey::create();
            key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
            key.path.clone()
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
        let key = TestKey::create();
        let _driver = key.create_subkey("Sample Driver");

        let location =
            RegistryLocation::resolve(key.base(), Some("Sample Driver")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Sample Driver"));
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_resolves_by_registered_driver_path() {
        let key = TestKey::create();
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
        let key = TestKey::create();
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
        let key = TestKey::create();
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
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        let driver = key.create_subkey("Sample Driver");
        for (name, value) in [
            (REGISTRY_SIDECAR_COMMAND, "sample-sidecar.exe"),
            (REGISTRY_PROTOCOL_TYPE, "protobuf"),
            (REGISTRY_SETUP_SCHEMA, r"C:\setup\schema.json"),
            (REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe"),
        ] {
            platform::registry::write_string(&driver, name, value).expect("write value");
        }

        let loaded =
            DriverConfig::load_for_driver_in(key.base(), Some("Sample Driver")).expect("load");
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
    fn registry_setup_values_win_over_the_property_file() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_SETUP_SCHEMA, "registry-schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, "registry-provider.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "setup.schema=file-schema.json\nsetup.provider=file-provider.exe\n",
        );

        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(
            loaded.config.setup_schema,
            Some(PathBuf::from("registry-schema.json"))
        );
        assert_eq!(
            loaded.config.setup_provider,
            Some("registry-provider.exe".to_owned())
        );
    }

    #[cfg(windows)]
    #[test]
    fn setup_values_load_from_the_property_file_when_absent() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "setup.schema=file-schema.json\nsetup.provider=file-provider.exe\n",
        );
        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(
            loaded.config.setup_schema,
            Some(PathBuf::from("file-schema.json"))
        );
        assert_eq!(
            loaded.config.setup_provider,
            Some("file-provider.exe".to_owned())
        );

        let without = tempfile::tempdir().expect("tempdir");
        let file = write_properties(without.path(), "");
        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(loaded.config.setup_schema, None);
        assert_eq!(loaded.config.setup_provider, None);
    }

    #[cfg(windows)]
    #[test]
    fn setup_only_values_do_not_satisfy_the_connection_config() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SETUP_SCHEMA, "schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, "provider.exe");

        assert!(matches!(
            DriverConfig::load_with(key.location(), &[]),
            Err(ConfigError::NotFound { .. })
        ));
    }

    #[cfg(windows)]
    #[test]
    fn registry_typed_required_value_classifies_as_im001() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        platform::registry::write_u32(
            key.key.as_ref().expect("the test key is open"),
            REGISTRY_SIDECAR_COMMAND,
            7,
        )
        .expect("write dword");

        let error = DriverConfig::load_for_driver_in(key.base(), None).expect_err("non-string");
        assert!(matches!(error, ConfigError::RegistryType { .. }));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_partial_without_file_classifies_as_im001() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let candidate = dir.path().join(CONFIG_FILE);
        let error = DriverConfig::load_with(key.location(), std::slice::from_ref(&candidate))
            .expect_err("missing");
        assert!(matches!(
            error,
            ConfigError::MissingPropertyFromSources { .. }
        ));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_only_complete_entry_has_no_failure() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let loaded = DriverConfig::load_for_driver_in(key.base(), None).expect("load");
        assert_eq!(
            loaded.config.implementation_cmd.as_deref(),
            Some("sidecar.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn flex_odbc_config_missing_file_with_complete_registry_is_im002() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");

        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("missing.properties");
        // SAFETY: configuration tests are serialized by --test-threads=1.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &missing) };

        let error = DriverConfig::load_for_driver_in(key.base(), None).expect_err("missing file");
        assert!(matches!(
            error,
            ConfigError::Io { ref source, .. }
                if source.kind() == std::io::ErrorKind::NotFound
        ));
        assert_eq!(error.sql_state(), "IM002");
    }
}
