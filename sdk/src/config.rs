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

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::connstr::{MAX_SCHEMA_BYTES, Schema};
use crate::error::ConfigError;
use crate::odbc_info::{InfoValue, override_info_type, parse_override};
use crate::odbc_types::SQLUSMALLINT;
use crate::platform;
use crate::sql_dialect::SqlDialect;
use crate::transport::TransportEndpoint;

/// The value-name prefix of a per-driver `SQLGetInfo` override.
#[cfg(windows)]
const INFO_OVERRIDE_PREFIX: &str = "SqlGetInfo.";

/// The test/deployment registry-base override, relative to `HKCU`.
pub const ODBCINST_ROOT_ENV: &str = "FLEX_ODBC_ODBCINST_ROOT";

/// Driver name registered by a setup DLL or installer. The registry driver
/// entry lives under `ODBCINST.INI\<DRIVER_NAME>`.
pub const DRIVER_NAME: &str = "flex-odbc";

/// The default host idle close, matching the server SDKs' idle timeout.
pub const DEFAULT_TRANSPORT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// The default transport-liveness backstop for one call: five minutes.
///
/// This is not an ODBC attribute. It bounds a call whose ODBC deadline is
/// absent or `0`, and `0` does not disable it.
pub const DEFAULT_TRANSPORT_MAX_CALL: Duration = Duration::from_secs(300);

/// The largest accepted `TransportMaxCallMs`: one hundred years.
///
/// A larger value is clamped here so `Instant::now() + backstop` can never
/// overflow the platform's clock and panic a call. The clamp is far beyond any
/// real call, so a normal positive value is used unchanged.
pub(crate) const MAX_TRANSPORT_MAX_CALL: Duration = Duration::from_secs(100 * 365 * 24 * 60 * 60);

/// The default readiness deadline for a host-launched sidecar.
pub const DEFAULT_SIDECAR_LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);

/// The default idle-stop grace for a host-launched sidecar.
pub const DEFAULT_SIDECAR_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub const REGISTRY_PROTOCOL_TYPE: &str = "ProtocolType";
pub const REGISTRY_TRANSPORT_ENDPOINT: &str = "TransportEndpoint";
pub const REGISTRY_TRANSPORT_IDLE_TIMEOUT: &str = "TransportIdleTimeoutMs";
pub const REGISTRY_TRANSPORT_MAX_CALL: &str = "TransportMaxCallMs";
pub const REGISTRY_TRANSPORT_TLS_CERT: &str = "TransportTlsCert";
pub const REGISTRY_TRANSPORT_TLS_KEY: &str = "TransportTlsKey";
pub const REGISTRY_TRANSPORT_TLS_SERVER_NAME: &str = "TransportTlsServerName";
pub const REGISTRY_TRANSPORT_TOKEN_FILE: &str = "TransportTokenFile";
pub const REGISTRY_SETUP_SCHEMA: &str = "SetupSchema";
pub const REGISTRY_SETUP_PROVIDER: &str = "SetupProvider";
pub const REGISTRY_SETUP_PROVIDER_SHA256: &str = "SetupProviderSha256";
pub const REGISTRY_SIDECAR_LAUNCH_EXECUTABLE: &str = "SidecarLaunchExecutable";
pub const REGISTRY_SIDECAR_LAUNCH_ARGS: &str = "SidecarLaunchArgs";
pub const REGISTRY_SIDECAR_LAUNCH_TIMEOUT: &str = "SidecarLaunchTimeoutMs";
pub const REGISTRY_SIDECAR_IDLE_TIMEOUT: &str = "SidecarIdleTimeoutMs";
pub const REGISTRY_SIDECAR_LAUNCH_SHA256: &str = "SidecarLaunchSha256";
pub const REGISTRY_SQL_DIALECT: &str = "SqlDialect";
pub const REGISTRY_TRACE_FILE: &str = "TraceFile";
pub const REGISTRY_TRACE_MAX_BYTES: &str = "TraceMaxBytes";

/// The diagnostic names used for the registry values.
pub const PROPERTY_PROTOCOL_TYPE: &str = "protocol.type";
pub const PROPERTY_TRANSPORT_ENDPOINT: &str = "transport.endpoint";
pub const PROPERTY_TRANSPORT_IDLE_TIMEOUT: &str = "transport.idle.timeout_ms";
pub const PROPERTY_TRANSPORT_TLS_CERT: &str = "transport.tls.cert";
pub const PROPERTY_TRANSPORT_TLS_KEY: &str = "transport.tls.key";
pub const PROPERTY_TRANSPORT_TLS_SERVER_NAME: &str = "transport.tls.server_name";
pub const PROPERTY_TRANSPORT_TOKEN_FILE: &str = "transport.token.file";
pub const PROPERTY_SETUP_SCHEMA: &str = "setup.schema";
pub const PROPERTY_SETUP_PROVIDER: &str = "setup.provider";
pub const PROPERTY_SETUP_PROVIDER_SHA256: &str = "setup.provider_sha256";
pub const PROPERTY_SIDECAR_LAUNCH_EXECUTABLE: &str = "sidecar.launch_executable";
pub const PROPERTY_SIDECAR_LAUNCH_ARGS: &str = "sidecar.launch_args";
pub const PROPERTY_SIDECAR_LAUNCH_TIMEOUT: &str = "sidecar.launch_timeout_ms";
pub const PROPERTY_SIDECAR_IDLE_TIMEOUT: &str = "sidecar.idle_timeout_ms";
pub const PROPERTY_SIDECAR_LAUNCH_SHA256: &str = "sidecar.launch_sha256";
pub const PROPERTY_SQL_DIALECT: &str = "sql.dialect";
pub const PROPERTY_TRACE_FILE: &str = "trace.file";
pub const PROPERTY_TRACE_MAX_BYTES: &str = "trace.max_bytes";

/// The `ODBCINST.INI` base key, in production under `HKLM`.
const ODBCINST_INI: &str = r"SOFTWARE\ODBC\ODBCINST.INI";

/// The raw authentication values from the driver key.
///
/// Resolution into TLS material and a token happens at
/// `SQLAllocHandle(ENV)`, because a file is read once then (ADR 0008
/// decision 2). Empty values are absent and never stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrpcAuthKeys {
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
    /// Wire protocol name; validated as `protobuf` at load.
    pub protocol_type: String,
    /// The configured endpoint. `None` in launch mode, where the host derives
    /// the loopback address and never reads a configured endpoint.
    pub transport_endpoint: Option<TransportEndpoint>,
    /// The host idle close interval. `Some` closes an idle channel after this
    /// long; `None` (the value `0`) disables the idle close.
    pub transport_idle_timeout: Option<Duration>,
    /// The transport-liveness backstop for one call, from
    /// `TransportMaxCallMs`. Not an ODBC attribute: it bounds a call whose ODBC
    /// deadline is absent or `0`, and `0` does not disable it.
    pub transport_max_call: Duration,
    /// Raw authentication values.
    pub grpc_auth: GrpcAuthKeys,
    /// Raw `SetupSchema` value.
    pub setup_schema: Option<PathBuf>,
    /// Raw `SetupProvider` value.
    pub setup_provider: Option<String>,
    /// Optional SHA-256 pin of the setup provider program (`SetupProviderSha256`).
    pub setup_provider_sha256: Option<[u8; 32]>,
    /// Per-driver `SqlGetInfo.<InfoTypeName>` overrides for the host-owned
    /// `SQLGetInfo` values. A malformed or ambiguous entry never appears here:
    /// the built-in default applies instead.
    pub info_overrides: Vec<(SQLUSMALLINT, InfoValue)>,
    /// Absolute path of a sidecar executable the host starts on demand. Present
    /// and non-empty enables launch mode.
    pub sidecar_launch_executable: Option<PathBuf>,
    /// Optional argument text appended after the executable, passed to the
    /// child verbatim (no shell, no expansion, no split). The host appends
    /// `--bind 127.0.0.1:<chosen port>` and `--launch-material-stdin`.
    pub sidecar_launch_args: Option<String>,
    /// Readiness deadline for the launched child. `None` (the value `0`)
    /// disables the deadline.
    pub sidecar_launch_timeout: Option<Duration>,
    /// Idle-stop grace for the launched child. `None` (the value `0`) disables
    /// the idle stop. Read only in launch mode.
    pub sidecar_idle_timeout: Option<Duration>,
    /// Optional SHA-256 pin of the launch executable. `None` means no pin.
    pub sidecar_launch_sha256: Option<[u8; 32]>,
    /// The input SQL dialect selected by `SqlDialect` (default `tsql`).
    pub sql_dialect: SqlDialect,
    /// Resolved call trace file path (`TraceFile`); `None` disables the
    /// driver-owned call trace. A relative value resolves against the DLL
    /// directory; an empty base disables it.
    pub trace_file: Option<PathBuf>,
    /// Effective call trace active-file cap in bytes (`TraceMaxBytes`),
    /// clamped to `1024..=1_073_741_824`; absent, empty, invalid, or
    /// non-positive is 10,485,760.
    pub trace_max_bytes: usize,
    /// The resolved registry key path, used as the launcher registry key.
    pub driver_key: String,
}

impl DriverConfig {
    /// Resolve the endpoint classification, credentials, and TLS/token
    /// material. `base` is the DLL directory; relative material paths resolve
    /// against it.
    pub fn grpc_client_plan(
        &self,
        base: &std::path::Path,
    ) -> Result<crate::transport::GrpcClientPlan, ConfigError> {
        crate::transport::build_grpc_client_plan(self, base)
    }
}

/// Test-only constructor for code that needs a `DriverConfig` without a
/// registry key.
#[cfg(test)]
impl DriverConfig {
    pub(crate) fn test_grpc(endpoint: &str, auth: GrpcAuthKeys) -> Self {
        Self {
            protocol_type: "protobuf".to_owned(),
            transport_endpoint: Some(
                TransportEndpoint::parse(endpoint).expect("a valid test endpoint"),
            ),
            transport_idle_timeout: Some(DEFAULT_TRANSPORT_IDLE_TIMEOUT),
            transport_max_call: DEFAULT_TRANSPORT_MAX_CALL,
            grpc_auth: auth,
            setup_schema: None,
            setup_provider: None,
            setup_provider_sha256: None,
            info_overrides: Vec::new(),
            sidecar_launch_executable: None,
            sidecar_launch_args: None,
            sidecar_launch_timeout: None,
            sidecar_idle_timeout: None,
            sidecar_launch_sha256: None,
            sql_dialect: SqlDialect::Tsql,
            trace_file: None,
            trace_max_bytes: crate::trace::DEFAULT_TRACE_MAX_BYTES,
            driver_key: String::new(),
        }
    }

    /// Test-only launch configuration. `auth` and `transport_idle_timeout` are
    /// deliberately populated so a test can prove the launch plan never reads
    /// them.
    pub(crate) fn test_launch(executable: PathBuf, auth: GrpcAuthKeys) -> Self {
        Self {
            protocol_type: "protobuf".to_owned(),
            transport_endpoint: None,
            transport_idle_timeout: Some(Duration::from_secs(7)),
            transport_max_call: DEFAULT_TRANSPORT_MAX_CALL,
            grpc_auth: auth,
            setup_schema: None,
            setup_provider: None,
            setup_provider_sha256: None,
            info_overrides: Vec::new(),
            sidecar_launch_executable: Some(executable),
            sidecar_launch_args: None,
            sidecar_launch_timeout: None,
            sidecar_idle_timeout: None,
            sidecar_launch_sha256: None,
            sql_dialect: SqlDialect::Tsql,
            trace_file: None,
            trace_max_bytes: crate::trace::DEFAULT_TRACE_MAX_BYTES,
            driver_key: "test-launch".to_owned(),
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

    /// Resolve a driver identifier against the production (or test-override)
    /// base.
    pub(crate) fn resolve_production(identifier: Option<&str>) -> Result<Self, ConfigError> {
        Self::resolve(&RegistryBase::production(), identifier)
    }

    /// The connection-path resolution: a registry failure falls back to the
    /// canonical default key location instead of failing the connect.
    pub(crate) fn for_connection(identifier: Option<&str>) -> Self {
        let base = RegistryBase::production();
        match Self::resolve(&base, identifier) {
            Ok(location) => location,
            Err(_) => Self {
                #[cfg(windows)]
                root: base.root,
                hive: base.hive,
                path: base.subkey(DRIVER_NAME),
            },
        }
    }

    /// The canonical resolved location path, used as the session map key.
    pub(crate) fn key(&self) -> &str {
        &self.path
    }

    /// Whether this location is the built-in default `flex-odbc` key.
    pub(crate) fn is_default(&self) -> bool {
        self.path
            .rsplit('\\')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(DRIVER_NAME))
    }

    pub(crate) fn display(&self) -> String {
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

/// Enumerate the base subkeys in their existing match order (ASCII-lowercased
/// name), returning the registry's actual casing for a case-insensitive match.
#[cfg(windows)]
fn canonical_subkey(base: &RegistryBase, candidate: &str) -> Result<Option<String>, ConfigError> {
    let base_display = base.display();
    let Some(key) = platform::registry::open(base.root, &base.path).map_err(|code| {
        ConfigError::RegistryOpen {
            key: base_display.clone(),
            code,
        }
    })?
    else {
        return Ok(None);
    };
    let mut names =
        platform::registry::enum_subkeys(&key).map_err(|code| ConfigError::RegistryEnum {
            key: base_display,
            code,
        })?;
    names.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(names
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case(candidate)))
}

/// The canonical `flex-odbc` fallback subkey name.
#[cfg(windows)]
fn canonical_default_subkey(base: &RegistryBase) -> Result<String, ConfigError> {
    match canonical_subkey(base, DRIVER_NAME)? {
        Some(name) => Ok(base.subkey(&name)),
        None => Ok(base.subkey(DRIVER_NAME)),
    }
}

/// Resolve the ODBCINST.INI subkey name for `identifier`, returning the
/// registry's canonical subkey casing.
#[cfg(windows)]
fn resolve_driver_key(
    base: &RegistryBase,
    identifier: Option<&str>,
) -> Result<String, ConfigError> {
    use platform::registry::RegistryValueError;

    let Some(identifier) = identifier.map(str::trim).filter(|value| !value.is_empty()) else {
        return canonical_default_subkey(base);
    };

    // Step 2: the identifier itself may be a registered subkey name, either a
    // driver description or a DLL path. Match case-insensitively to obtain the
    // registry's actual subkey casing.
    if let Some(name) = canonical_subkey(base, identifier)? {
        return Ok(base.subkey(&name));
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

    // Step 4: the built-in fallback, with the registry's canonical casing.
    canonical_default_subkey(base)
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
    protocol_type: Option<String>,
    transport_endpoint: Option<String>,
    transport_idle_timeout: Option<String>,
    transport_max_call: Option<String>,
    tls_cert: Option<String>,
    tls_key: Option<String>,
    tls_server_name: Option<String>,
    token_file: Option<String>,
    setup_schema: Option<String>,
    setup_provider: Option<String>,
    setup_provider_sha256: Option<String>,
    sidecar_launch_executable: Option<String>,
    sidecar_launch_args: Option<String>,
    sidecar_launch_timeout: Option<String>,
    sidecar_idle_timeout: Option<String>,
    sidecar_launch_sha256: Option<String>,
    sql_dialect: Option<String>,
    trace_file: Option<String>,
    trace_max_bytes: Option<String>,
    /// Parsed `SqlGetInfo.*` overrides, sorted by InfoType.
    info_overrides: Vec<(SQLUSMALLINT, InfoValue)>,
}

impl RegistryValues {
    /// Whether the key supplies any connection configuration. Setup values do
    /// not count: they must not turn an otherwise empty key into a usable
    /// configuration. Unknown values, including a stale `SidecarCommand` or
    /// `TransportType`, are not read and do not count. A launch value counts:
    /// a launch-only key is present configuration, so its missing required
    /// values are `IM001`, never `IM002`. A whitespace-only value is absent,
    /// matching `resolve`'s trim.
    fn has_any_connection_value(&self) -> bool {
        [
            &self.protocol_type,
            &self.transport_endpoint,
            &self.tls_cert,
            &self.tls_key,
            &self.tls_server_name,
            &self.token_file,
            &self.sidecar_launch_executable,
        ]
        .into_iter()
        .any(|value| {
            value
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
        })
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
        Self::load_by_resolved_location(&registry)
    }

    /// Load the driver configuration from an already-resolved registry
    /// location without re-running `resolve_driver_key`.
    pub(crate) fn load_by_resolved_location(
        registry: &RegistryLocation,
    ) -> Result<LoadedConfig, ConfigError> {
        let values = read_registry(registry)?;
        if !values.has_any_connection_value() {
            return Err(ConfigError::NotFound {
                key: registry.display(),
            });
        }
        let mut config = Self::resolve(&values, &registry.display())?;
        let base = platform::current_module_dir().unwrap_or_default();
        config.trace_file = resolve_trace_file(config.trace_file, &base);
        Ok(LoadedConfig { config, base })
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

        let protocol_type =
            value(&values.protocol_type).ok_or_else(|| missing(PROPERTY_PROTOCOL_TYPE))?;
        if !protocol_type.eq_ignore_ascii_case("protobuf") {
            return Err(ConfigError::UnsupportedProtocol(protocol_type));
        }
        // Launch values are read only when `SidecarLaunchExecutable` is present
        // and non-empty; without it the other launch values are inert and never
        // parsed.
        let launch = values
            .sidecar_launch_executable
            .as_deref()
            .map(str::trim)
            .filter(|raw| !raw.is_empty())
            .map(|raw| validate_launch_path(raw, values.sidecar_launch_sha256.as_deref()))
            .transpose()?;
        let (sidecar_launch_executable, sidecar_launch_sha256) = match launch {
            Some((path, sha256)) => (Some(path), sha256),
            None => (None, None),
        };

        // The transport-liveness backstop applies to operator-started and
        // host-launched channels alike: it bounds a call whose ODBC deadline is
        // absent, so it is read in both modes.
        let transport_max_call = parse_max_call(value(&values.transport_max_call).as_deref())?;

        // `SqlDialect` is read in both launch and non-launch modes: it is not a
        // transport value. Absent, empty, or whitespace-only means `tsql`.
        let sql_dialect = match values
            .sql_dialect
            .as_deref()
            .map(|raw| raw.trim_matches(|ch: char| ch.is_ascii_whitespace()))
            .filter(|raw| !raw.is_empty())
        {
            Some(raw) => SqlDialect::parse(raw).ok_or_else(|| ConfigError::InvalidSqlDialect {
                value: raw.to_owned(),
            })?,
            None => SqlDialect::Tsql,
        };

        // In launch mode the host derives the endpoint and mints its own
        // material, so no transport value is parsed or validated. Outside
        // launch mode the endpoint, idle close, and credential rule apply
        // exactly as before.
        let (
            transport_endpoint,
            transport_idle_timeout,
            grpc_auth,
            sidecar_launch_args,
            sidecar_launch_timeout,
            sidecar_idle_timeout,
        ) = match &sidecar_launch_executable {
            Some(_) => {
                let args = validate_launch_args(value(&values.sidecar_launch_args).as_deref())?;
                let launch_timeout = parse_launch_timeout(
                    PROPERTY_SIDECAR_LAUNCH_TIMEOUT,
                    value(&values.sidecar_launch_timeout).as_deref(),
                    DEFAULT_SIDECAR_LAUNCH_TIMEOUT,
                )?;
                let idle_timeout = parse_launch_timeout(
                    PROPERTY_SIDECAR_IDLE_TIMEOUT,
                    value(&values.sidecar_idle_timeout).as_deref(),
                    DEFAULT_SIDECAR_IDLE_TIMEOUT,
                )?;
                (
                    None,
                    None,
                    GrpcAuthKeys::default(),
                    args,
                    launch_timeout,
                    idle_timeout,
                )
            }
            None => {
                let transport_idle_timeout =
                    parse_idle_timeout(value(&values.transport_idle_timeout).as_deref())?;
                let grpc_auth = GrpcAuthKeys {
                    cert: value(&values.tls_cert).map(PathBuf::from),
                    key: value(&values.tls_key).map(PathBuf::from),
                    server_name: value(&values.tls_server_name),
                    token_file: value(&values.token_file).map(PathBuf::from),
                };
                let endpoint_text = value(&values.transport_endpoint)
                    .ok_or_else(|| missing(PROPERTY_TRANSPORT_ENDPOINT))?;
                let endpoint = TransportEndpoint::parse(&endpoint_text)?;
                crate::transport::validate_credentials(&endpoint, &endpoint_text, &grpc_auth)?;
                (
                    Some(endpoint),
                    transport_idle_timeout,
                    grpc_auth,
                    None,
                    None,
                    None,
                )
            }
        };

        let setup_provider = value(&values.setup_provider);
        let setup_provider_sha256 = parse_setup_provider_sha256(
            setup_provider.as_deref(),
            values.setup_provider_sha256.as_deref(),
        )?;

        Ok(Self {
            protocol_type,
            transport_endpoint,
            transport_idle_timeout,
            transport_max_call,
            grpc_auth,
            setup_schema: value(&values.setup_schema).map(PathBuf::from),
            setup_provider,
            setup_provider_sha256,
            info_overrides: values.info_overrides.clone(),
            sidecar_launch_executable,
            sidecar_launch_args,
            sidecar_launch_timeout,
            sidecar_idle_timeout,
            sidecar_launch_sha256,
            sql_dialect,
            trace_file: values
                .trace_file
                .as_deref()
                .map(str::trim)
                .filter(|raw| !raw.is_empty())
                .map(PathBuf::from),
            trace_max_bytes: crate::trace::parse_trace_max_bytes(values.trace_max_bytes.as_deref()),
            driver_key: key.to_owned(),
        })
    }
}

/// Resolve `TraceFile` against the DLL directory.
///
/// An absolute path is kept as is. A relative path resolves against `base`
/// (the DLL directory); when `base` is empty the trace is disabled (`None`).
/// The process CWD is never used.
fn resolve_trace_file(raw: Option<PathBuf>, base: &Path) -> Option<PathBuf> {
    let path = raw?;
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.is_absolute() {
        return Some(path);
    }
    if base.as_os_str().is_empty() {
        return None;
    }
    Some(base.join(path))
}

/// The launch-path guard held from the spawn-time recheck through the spawn.
#[cfg(windows)]
pub(crate) use crate::platform::security::LaunchPathGuard;

/// A non-Windows placeholder so the crate still compiles off Windows.
#[cfg(not(windows))]
pub(crate) struct LaunchPathGuard {
    path: PathBuf,
}

#[cfg(not(windows))]
impl LaunchPathGuard {
    pub(crate) fn sha256(&self) -> std::io::Result<[u8; 32]> {
        crate::platform::file_sha256(&self.path)
    }
}

/// Validate a `SidecarLaunchExecutable` path: absolute, existing, a file, and
/// (on Windows) the executable, immediate-parent, and ancestor directory DACLs
/// accept only accepted principals. Then parse the optional SHA-256 pin and,
/// when present, hash the held executable handle and compare.
fn validate_launch_path(
    raw: &str,
    sha256_raw: Option<&str>,
) -> Result<(PathBuf, Option<[u8; 32]>), ConfigError> {
    let path = PathBuf::from(raw);
    let invalid = |reason: &'static str| ConfigError::InvalidLaunchPath {
        value: raw.to_owned(),
        reason,
    };
    if !path.is_absolute() {
        return Err(invalid("the path must be absolute"));
    }
    if !path.exists() {
        return Err(invalid("the file does not exist"));
    }
    if !path.is_file() {
        return Err(invalid("the path is not a file"));
    }
    #[cfg(windows)]
    let guard = crate::platform::security::check_launch_path_dacl_guard(&path).map_err(invalid)?;
    #[cfg(not(windows))]
    let guard = LaunchPathGuard { path: path.clone() };
    let sha256 = parse_launch_sha256(sha256_raw, REGISTRY_SIDECAR_LAUNCH_SHA256)?;
    if let Some(expected) = sha256 {
        check_launch_sha256(&guard, expected).map_err(invalid)?;
    }
    drop(guard);
    Ok((path, sha256))
}

/// Re-run the launch-path access-control check and, when a pin is present, the
/// SHA-256 check from the held handle immediately before a spawn. The returned
/// guard keeps the executable and immediate-parent handles open until dropped.
pub(crate) fn recheck_launch_path(
    path: &Path,
    sha256: Option<[u8; 32]>,
) -> Result<LaunchPathGuard, ConfigError> {
    let invalid = |reason: &'static str| ConfigError::InvalidLaunchPath {
        value: path.display().to_string(),
        reason,
    };
    #[cfg(windows)]
    let guard = crate::platform::security::check_launch_path_dacl_guard(path).map_err(invalid)?;
    #[cfg(not(windows))]
    let guard = LaunchPathGuard {
        path: path.to_path_buf(),
    };
    if let Some(expected) = sha256 {
        check_launch_sha256(&guard, expected).map_err(invalid)?;
    }
    Ok(guard)
}

/// Compare the held executable handle's SHA-256 with `expected`, returning the
/// fixed diagnostic fragment on a mismatch or an unreadable file.
fn check_launch_sha256(guard: &LaunchPathGuard, expected: [u8; 32]) -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        crate::platform::security::check_launch_path_sha256(guard, expected)
    }
    #[cfg(not(windows))]
    {
        let digest = guard
            .sha256()
            .map_err(|_| "the file could not be read for the SHA-256 check")?;
        if digest == expected {
            Ok(())
        } else {
            Err("the file's SHA-256 does not match SidecarLaunchSha256")
        }
    }
}

/// Parse `SetupProviderSha256` only when a provider is configured; without one
/// the pin is inert.
fn parse_setup_provider_sha256(
    provider: Option<&str>,
    raw: Option<&str>,
) -> Result<Option<[u8; 32]>, ConfigError> {
    if provider.is_none() {
        return Ok(None);
    }
    parse_launch_sha256(raw, REGISTRY_SETUP_PROVIDER_SHA256)
}

/// Parse a SHA-256 pin property: absent, empty, or whitespace-only is no pin;
/// otherwise ASCII-trimmed 64 hexadecimal characters (case-insensitive).
fn parse_launch_sha256(
    raw: Option<&str>,
    property: &'static str,
) -> Result<Option<[u8; 32]>, ConfigError> {
    let Some(text) = raw
        .map(|raw| raw.trim_matches(|character: char| character.is_ascii_whitespace()))
        .filter(|text| !text.is_empty())
    else {
        return Ok(None);
    };
    let invalid = || ConfigError::InvalidLaunchSha256 {
        property,
        value: text.to_owned(),
    };
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return Err(invalid());
    }
    let mut out = [0_u8; 32];
    for index in 0..32 {
        let (Some(high), Some(low)) =
            (hex_digit(bytes[index * 2]), hex_digit(bytes[index * 2 + 1]))
        else {
            return Err(invalid());
        };
        out[index] = (high << 4) | low;
    }
    Ok(Some(out))
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Validate `SidecarLaunchArgs` in launch mode. The value is optional; when
/// present it is kept verbatim. The host owns the bind address and port, so a
/// bind option or the retired `{port}` placeholder is rejected rather than
/// silently overridden.
fn validate_launch_args(raw: Option<&str>) -> Result<Option<String>, ConfigError> {
    let invalid = |value: &str, reason: &'static str| ConfigError::InvalidLaunchArgs {
        value: value.to_owned(),
        reason,
    };
    let Some(args) = raw.filter(|args| !args.trim().is_empty()) else {
        return Ok(None);
    };
    if args.contains("{port}") {
        return Err(invalid(
            args,
            "the host supplies the port; remove the {port} placeholder",
        ));
    }
    for token in args.split_ascii_whitespace() {
        if token == "--bind"
            || token == "-bind"
            || token.starts_with("--bind=")
            || token.starts_with("-bind=")
        {
            return Err(invalid(
                args,
                "the host supplies --bind 127.0.0.1:<port>; remove the bind option",
            ));
        }
    }
    Ok(Some(args.to_owned()))
}

/// Parse a launch timeout: decimal milliseconds, absent or empty is `default`,
/// and `0` disables it (`None`).
fn parse_launch_timeout(
    property: &'static str,
    raw: Option<&str>,
    default: Duration,
) -> Result<Option<Duration>, ConfigError> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(Some(default));
    };
    let millis: u64 = text
        .parse()
        .map_err(|_| ConfigError::InvalidLaunchTimeout {
            property,
            value: text.to_owned(),
        })?;
    Ok((millis != 0).then(|| Duration::from_millis(millis)))
}

/// Parse `TransportIdleTimeoutMs`: decimal milliseconds, absent or empty is
/// [`DEFAULT_TRANSPORT_IDLE_TIMEOUT`], and `0` disables the idle close.
fn parse_idle_timeout(raw: Option<&str>) -> Result<Option<Duration>, ConfigError> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(Some(DEFAULT_TRANSPORT_IDLE_TIMEOUT));
    };
    let millis: u64 = text.parse().map_err(|_| ConfigError::InvalidIdleTimeout {
        value: text.to_owned(),
    })?;
    Ok((millis != 0).then(|| Duration::from_millis(millis)))
}

/// Parse `TransportMaxCallMs`: decimal milliseconds.
///
/// Absent, empty, or `0` is [`DEFAULT_TRANSPORT_MAX_CALL`]; a positive value
/// overrides it. Unlike the idle close, `0` does not disable the backstop.
fn parse_max_call(raw: Option<&str>) -> Result<Duration, ConfigError> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(DEFAULT_TRANSPORT_MAX_CALL);
    };
    let millis: u64 = text.parse().map_err(|_| ConfigError::InvalidMaxCall {
        value: text.to_owned(),
    })?;
    Ok(if millis == 0 {
        DEFAULT_TRANSPORT_MAX_CALL
    } else {
        Duration::from_millis(millis).min(MAX_TRANSPORT_MAX_CALL)
    })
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

    // Launch mode is determined from the raw `SidecarLaunchExecutable` first.
    // In launch mode the host derives the endpoint and mints its own material,
    // so none of the six transport values is read at all: their syntax and even
    // their registry type are ignored.
    let sidecar_launch_executable = read(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE)?;
    let launch_on = sidecar_launch_executable
        .as_deref()
        .is_some_and(|raw| !raw.trim().is_empty());
    // The optional executable pin is part of the launch read set: outside
    // launch mode it is inert and not read at all.
    let sidecar_launch_sha256 = if launch_on {
        read(REGISTRY_SIDECAR_LAUNCH_SHA256)?
    } else {
        None
    };
    // The setup provider pin is read only when `SetupProvider` is present and
    // non-empty; otherwise it is inert and not read at all.
    let setup_provider = read(REGISTRY_SETUP_PROVIDER)?;
    let setup_provider_on = setup_provider
        .as_deref()
        .is_some_and(|raw| !raw.trim().is_empty());
    let setup_provider_sha256 = if setup_provider_on {
        read(REGISTRY_SETUP_PROVIDER_SHA256)?
    } else {
        None
    };
    let (
        transport_endpoint,
        transport_idle_timeout,
        tls_cert,
        tls_key,
        tls_server_name,
        token_file,
    ) = if launch_on {
        (None, None, None, None, None, None)
    } else {
        (
            read(REGISTRY_TRANSPORT_ENDPOINT)?,
            read(REGISTRY_TRANSPORT_IDLE_TIMEOUT)?,
            read(REGISTRY_TRANSPORT_TLS_CERT)?,
            read(REGISTRY_TRANSPORT_TLS_KEY)?,
            read(REGISTRY_TRANSPORT_TLS_SERVER_NAME)?,
            read(REGISTRY_TRANSPORT_TOKEN_FILE)?,
        )
    };

    // Trace values are diagnostic-only: a read failure or a non-string type
    // never fails configuration (`IM001`); the value is treated as absent.
    let read_lenient = |name: &'static str| -> Option<String> {
        platform::registry::read_string(&key, name).ok().flatten()
    };

    Ok(RegistryValues {
        protocol_type: read(REGISTRY_PROTOCOL_TYPE)?,
        transport_endpoint,
        transport_idle_timeout,
        transport_max_call: read(REGISTRY_TRANSPORT_MAX_CALL)?,
        tls_cert,
        tls_key,
        tls_server_name,
        token_file,
        setup_schema: read(REGISTRY_SETUP_SCHEMA)?,
        setup_provider,
        setup_provider_sha256,
        sidecar_launch_executable,
        sidecar_launch_args: read(REGISTRY_SIDECAR_LAUNCH_ARGS)?,
        sidecar_launch_timeout: read(REGISTRY_SIDECAR_LAUNCH_TIMEOUT)?,
        sidecar_idle_timeout: read(REGISTRY_SIDECAR_IDLE_TIMEOUT)?,
        sidecar_launch_sha256,
        sql_dialect: read(REGISTRY_SQL_DIALECT)?,
        trace_file: read_lenient(REGISTRY_TRACE_FILE),
        trace_max_bytes: read_lenient(REGISTRY_TRACE_MAX_BYTES),
        info_overrides: read_info_overrides(&key),
    })
}

/// The InfoType name after a leading `SqlGetInfo.` prefix, matched ASCII
/// case-insensitively. A value name without the prefix is not an override.
#[cfg(windows)]
fn info_override_info_name(value_name: &str) -> Option<&str> {
    value_name
        .get(..INFO_OVERRIDE_PREFIX.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(INFO_OVERRIDE_PREFIX))
        .map(|_| &value_name[INFO_OVERRIDE_PREFIX.len()..])
}

/// Read and parse the driver key's `SqlGetInfo.<InfoTypeName>` overrides.
///
/// The registry spelling knowledge stays here; the name table and payload
/// decoding live in [`crate::odbc_info`]. Enumeration, a non-string type, an
/// empty value, and a per-value read failure are all ignored: an override that
/// cannot be applied never fails configuration or a connection.
#[cfg(windows)]
fn read_info_overrides(key: &platform::registry::Key) -> Vec<(SQLUSMALLINT, InfoValue)> {
    use platform::registry::RegistryValueError;
    use std::collections::BTreeMap;

    let Ok(mut names) = platform::registry::enum_value_names(key) else {
        return Vec::new();
    };
    // Iterate deterministically so alias resolution is reproducible.
    names.sort_by_key(|name| name.to_ascii_lowercase());

    // One InfoType may be spelled more than once (its ODBC 2.0 alias). All
    // spellings of one id are parsed together: a malformed spelling or two
    // disagreeing values leaves the built-in default.
    let mut groups: BTreeMap<SQLUSMALLINT, Vec<Option<InfoValue>>> = BTreeMap::new();
    for name in names {
        let Some(info_name) = info_override_info_name(&name) else {
            continue;
        };
        let Some(info_type) = override_info_type(info_name) else {
            continue;
        };
        match platform::registry::read_string(key, &name) {
            Ok(Some(value)) if !value.is_empty() => {
                // The name resolved above; `parse_override` decodes the payload
                // and yields `None` when it is malformed.
                let parsed = parse_override(info_name, &value).map(|(_, value)| value);
                groups.entry(info_type).or_default().push(parsed);
            }
            // Empty is absent; a non-string type or a vanished value is not a
            // spelling, so it does not make an alias pair ambiguous.
            Ok(_) | Err(RegistryValueError::Type(_)) => {}
            Err(RegistryValueError::Read(_)) => {}
        }
    }

    groups
        .into_iter()
        .filter_map(|(info_type, spellings)| {
            resolve_spellings(spellings).map(|value| (info_type, value))
        })
        .collect()
}

/// Resolve every spelling of one InfoType: the shared value only when every
/// spelling parsed and they agree, else `None` (the built-in default).
#[cfg(windows)]
fn resolve_spellings(spellings: Vec<Option<InfoValue>>) -> Option<InfoValue> {
    let mut spellings = spellings.into_iter();
    let first = spellings.next()??;
    spellings
        .all(|value| value.as_ref() == Some(&first))
        .then_some(first)
}

#[cfg(not(windows))]
fn read_registry(_location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    Ok(RegistryValues::default())
}

/// The setup schema of the resolved driver key, for the `SQLDriverConnect`
/// echo's `SAVEFILE` secret omission.
///
/// This is a driver-key registry read only: `identifier` selects the
/// ODBCINST.INI key (the `flex-odbc` fallback when absent or blank), the key's
/// `SetupSchema` value names a version-1 JSON document, and the file is read
/// with the setup engine's size bound. There is no DSN resolution and no
/// sidecar. The path must be absolute, as the setup engine requires (ADR 0008);
/// a relative value is rejected as unreadable and never resolved against the
/// process CWD. A missing, unreadable, relative, or malformed schema is `None`.
pub(crate) fn setup_schema_for_driver(identifier: Option<&str>) -> Option<Schema> {
    let base = RegistryBase::production();
    let location = RegistryLocation::resolve(&base, identifier).ok()?;
    let path = read_setup_schema(&location)?;
    let path = Path::new(&path);
    if !path.is_absolute() {
        return None;
    }
    read_setup_schema_file(path)
}

/// Read only the driver key's `SetupSchema` value. An absent value, or one of
/// the wrong registry type, is `None`.
#[cfg(windows)]
fn read_setup_schema(location: &RegistryLocation) -> Option<String> {
    let key = platform::registry::open(location.root, &location.path).ok()??;
    platform::registry::read_string(&key, REGISTRY_SETUP_SCHEMA)
        .ok()
        .flatten()
        .filter(|value| !value.is_empty())
}

#[cfg(not(windows))]
fn read_setup_schema(_location: &RegistryLocation) -> Option<String> {
    None
}

/// Parse the resolved driver's setup schema from `DriverConfig.setup_schema`.
///
/// The path must be absolute (as the setup engine requires); a missing,
/// unreadable, relative, or malformed schema is `None`, so the trace redactor
/// falls back to the seven reserved secret keys.
pub(crate) fn setup_schema_from_config(path: Option<&Path>) -> Option<Schema> {
    let path = path?;
    if !path.is_absolute() {
        return None;
    }
    read_setup_schema_file(path)
}

/// Read and parse a setup schema within the engine's size bound.
fn read_setup_schema_file(path: &Path) -> Option<Schema> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_SCHEMA_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    Schema::parse_bytes(&bytes).ok()
}

/// Test-only driver key used by the SDK unit tests.
///
/// A failed registry setup panics so the test fails with the Windows error;
/// clippy's test allowances do not recognize the `all(test, windows)` gate.
#[cfg(all(test, windows))]
#[allow(clippy::expect_used, clippy::panic)]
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

        /// A key that loads but is unusable: a plaintext endpoint.
        pub(crate) fn unusable() -> Self {
            let key = Self::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            key.set(REGISTRY_TRANSPORT_ENDPOINT, "http://127.0.0.1:1");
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
            platform::registry::delete(self.base.root, &self.base.path).unwrap_or(());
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
    use crate::odbc::{
        SQL_CATALOG_TERM, SQL_COLUMN_ALIAS, SQL_DRIVER_ODBC_VER, SQL_GROUP_BY,
        SQL_MAX_COLUMNS_IN_SELECT, SQL_MAX_CONCURRENT_ACTIVITIES,
    };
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
    fn grpc_key() -> TestDriverKey {
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
        key
    }

    #[test]
    fn transport_max_call_defaults_and_overrides() {
        for raw in [None, Some(""), Some("   "), Some("0")] {
            assert!(
                matches!(
                    parse_max_call(raw),
                    Ok(value) if value == DEFAULT_TRANSPORT_MAX_CALL
                ),
                "absent, empty, and 0 mean the 300 s backstop: {raw:?}"
            );
        }
        assert!(
            matches!(
                parse_max_call(Some("250")),
                Ok(value) if value == Duration::from_millis(250)
            ),
            "a positive value overrides the backstop"
        );
        assert!(
            parse_max_call(Some("abc")).is_err(),
            "an unusable value is a configuration error"
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_parses_endpoint_and_protocol() {
        for protocol in ["protobuf", "PROTOBUF", "Protobuf"] {
            let key = grpc_key();
            key.set(REGISTRY_PROTOCOL_TYPE, protocol);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.protocol_type, protocol);
            assert_eq!(
                loaded.config.transport_endpoint,
                Some(TransportEndpoint::parse("https://127.0.0.1:443").expect("parse"))
            );
            assert_eq!(
                loaded.config.grpc_auth.token_file,
                Some(PathBuf::from("token"))
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_missing_endpoint_im001() {
        for endpoint in [None, Some("")] {
            let key = TestDriverKey::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            if let Some(endpoint) = endpoint {
                key.set(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
            }
            let error = load(&key).expect_err("missing endpoint");
            assert!(
                matches!(
                    &error,
                    ConfigError::MissingRegistryValue {
                        property: "transport.endpoint",
                        ..
                    }
                ),
                "{error}"
            );
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_missing_protocol_im001() {
        for protocol in [None, Some("")] {
            let key = TestDriverKey::new();
            key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
            key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
            if let Some(protocol) = protocol {
                key.set(REGISTRY_PROTOCOL_TYPE, protocol);
            }
            let error = load(&key).expect_err("missing protocol");
            assert!(
                matches!(
                    &error,
                    ConfigError::MissingRegistryValue {
                        property: "protocol.type",
                        ..
                    }
                ),
                "{error}"
            );
            assert!(error.to_string().contains("protocol.type"), "{error}");
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_non_protobuf_protocol_im001() {
        let key = grpc_key();
        key.set(REGISTRY_PROTOCOL_TYPE, "carrier-pigeon");
        let error = load(&key).expect_err("unsupported protocol");
        assert!(
            matches!(&error, ConfigError::UnsupportedProtocol(value) if value == "carrier-pigeon"),
            "{error}"
        );
        assert!(error.to_string().contains("protocol.type"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_unparseable_endpoint_im001() {
        let key = grpc_key();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "not-a-url");
        let error = load(&key).expect_err("invalid endpoint");
        assert!(
            matches!(error, ConfigError::InvalidEndpoint { .. }),
            "{error}"
        );
        assert!(error.to_string().contains("https://host[:port]"), "{error}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_plaintext_endpoint_im001() {
        let key = grpc_key();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "http://127.0.0.1:1");
        let error = load(&key).expect_err("plaintext endpoint");
        assert!(
            error
                .to_string()
                .contains("only the https scheme is accepted"),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_missing_credential_im001() {
        let loopback = TestDriverKey::new();
        loopback.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        loopback.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        let error = load(&loopback).expect_err("loopback credential");
        assert!(
            matches!(error, ConfigError::CredentialRequired { .. }),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");

        let remote = TestDriverKey::new();
        remote.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        remote.set(REGISTRY_TRANSPORT_ENDPOINT, "https://example.com:443");
        let error = load(&remote).expect_err("remote credential");
        assert!(
            matches!(error, ConfigError::CredentialRequired { .. }),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");
        let message = error.to_string();
        assert!(
            message
                .starts_with("the endpoint https://example.com:443 requires a client certificate"),
            "{message}"
        );

        let half = grpc_key();
        half.set(REGISTRY_TRANSPORT_TLS_CERT, "cert.pem");
        let error = load(&half).expect_err("incomplete identity");
        assert!(
            matches!(error, ConfigError::IncompleteTlsIdentity),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn registry_stale_keys_ignored() {
        let key = grpc_key();
        key.set("TransportType", "pipe");
        key.set("SidecarCommand", r"C:\nope.exe");
        key.set("IpcTimeoutMs", "1");
        let loaded = load(&key).expect("stale keys are ignored");
        assert_eq!(
            loaded.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://127.0.0.1:443").expect("parse"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_stale_keys_only_is_not_found_im002() {
        let key = TestDriverKey::new();
        key.set("TransportType", "pipe");
        key.set("SidecarCommand", r"C:\nope.exe");
        key.set("IpcTimeoutMs", "1");
        let error = load(&key).expect_err("no connection values");
        assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn registry_grpc_tls_and_token_file_accepted() {
        let key = grpc_key();
        key.set(REGISTRY_TRANSPORT_TLS_CERT, "cert.pem");
        key.set(REGISTRY_TRANSPORT_TLS_KEY, "key.pem");
        key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "server.example");
        let loaded = load(&key).expect("load");
        assert_eq!(
            loaded.config.grpc_auth,
            GrpcAuthKeys {
                cert: Some(PathBuf::from("cert.pem")),
                key: Some(PathBuf::from("key.pem")),
                server_name: Some("server.example".to_owned()),
                token_file: Some(PathBuf::from("token")),
            }
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_stale_transport_tls_ca_alone_is_not_found_im002() {
        let key = TestDriverKey::new();
        key.set("TransportTlsCa", "ca.pem");
        let error = load(&key).expect_err("the removed CA value is not configuration");
        assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn registry_transport_tls_ca_selects_no_root_and_is_not_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let token = temp.path().join("token");
        std::fs::write(&token, b"stale-ca-token\n").expect("write the token");
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        // A value that would be an unreadable file if it were still read.
        key.set(
            "TransportTlsCa",
            &temp.path().join("missing.pem").display().to_string(),
        );
        let loaded = load(&key).expect("a stale CA value is ignored, never IM001");
        loaded
            .config
            .grpc_client_plan(temp.path())
            .expect("the stale CA path is never read");
    }

    #[cfg(windows)]
    #[test]
    fn registry_setup_values_load() {
        let key = grpc_key();
        key.set(REGISTRY_SETUP_SCHEMA, r"C:\setup\schema.json");
        key.set(REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe");
        key.set(REGISTRY_SETUP_PROVIDER_SHA256, &setup_hex(&[0x5A; 32]));
        let loaded = load(&key).expect("load");
        assert_eq!(
            loaded.config.setup_schema,
            Some(PathBuf::from(r"C:\setup\schema.json"))
        );
        assert_eq!(
            loaded.config.setup_provider,
            Some(r"C:\setup\provider.exe".to_owned())
        );
        assert_eq!(loaded.config.setup_provider_sha256, Some([0x5A; 32]));
    }

    #[cfg(windows)]
    #[test]
    fn registry_setup_values_absent_are_none() {
        let loaded = load(&grpc_key()).expect("load");
        assert_eq!(loaded.config.setup_schema, None);
        assert_eq!(loaded.config.setup_provider, None);
        assert_eq!(loaded.config.setup_provider_sha256, None);
    }

    #[cfg(windows)]
    fn setup_key() -> TestDriverKey {
        let key = grpc_key();
        key.set(REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe");
        key
    }

    #[cfg(windows)]
    fn setup_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_constants_match_the_driver_key_names() {
        assert_eq!(REGISTRY_SETUP_PROVIDER_SHA256, "SetupProviderSha256");
        assert_eq!(PROPERTY_SETUP_PROVIDER_SHA256, "setup.provider_sha256");
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_absent_or_empty_is_none() {
        for raw in [None, Some(""), Some("   "), Some("\t\n")] {
            let key = setup_key();
            if let Some(raw) = raw {
                key.set(REGISTRY_SETUP_PROVIDER_SHA256, raw);
            }
            let loaded = load(&key).expect("load");
            assert!(loaded.config.setup_provider_sha256.is_none(), "{raw:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_accepts_upper_and_lower_hex() {
        let digest = [0xAB_u8; 32];
        let lower = setup_hex(&digest);
        let upper = lower.to_ascii_uppercase();
        for raw in [
            lower.clone(),
            upper.clone(),
            format!("  {lower}  "),
            format!("\t{upper}\n"),
        ] {
            let key = setup_key();
            key.set(REGISTRY_SETUP_PROVIDER_SHA256, &raw);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.setup_provider_sha256, Some(digest), "{raw:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_malformed_is_im001() {
        let valid = setup_hex(&[0xAB; 32]);
        let malformed = [
            "abc".to_owned(),
            valid[..63].to_owned(),
            format!("{valid}0"),
            "g".repeat(64),
            format!("{} {}", &valid[..32], &valid[32..]),
            format!("0x{}", &valid[..62]),
            format!("\u{00A0}{valid}\u{00A0}"),
            format!("\u{2003}{valid}"),
        ];
        for raw in malformed {
            let key = setup_key();
            key.set(REGISTRY_SETUP_PROVIDER_SHA256, &raw);
            let error = load(&key).expect_err("malformed pin");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchSha256 { property, .. }
                        if *property == "SetupProviderSha256"
                ),
                "{raw:?}: {error}"
            );
            assert_eq!(error.sql_state(), "IM001");
        }

        let key = setup_key();
        key.set(REGISTRY_SETUP_PROVIDER_SHA256, "abc");
        let error = load(&key).expect_err("malformed pin");
        assert_eq!(
            error.to_string(),
            "invalid SetupProviderSha256 'abc': expected 64 hexadecimal characters"
        );
        let rendered = format!("{error:?}");
        assert!(rendered.contains("InvalidLaunchSha256"), "{rendered}");
        assert!(rendered.contains("property"), "{rendered}");
        assert!(rendered.contains("SetupProviderSha256"), "{rendered}");
        assert!(rendered.contains("value"), "{rendered}");
        assert!(rendered.contains("abc"), "{rendered}");
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_without_a_provider_is_inert() {
        let valid = "0".repeat(64);
        for provider in [None, Some(""), Some("   ")] {
            for raw in ["abc", valid.as_str()] {
                let key = grpc_key();
                if let Some(provider) = provider {
                    key.set(REGISTRY_SETUP_PROVIDER, provider);
                }
                key.set(REGISTRY_SETUP_PROVIDER_SHA256, raw);
                let loaded = load(&key).expect("inert pin");
                assert!(
                    loaded.config.setup_provider_sha256.is_none(),
                    "{provider:?} {raw:?}"
                );
            }

            let key = grpc_key();
            if let Some(provider) = provider {
                key.set(REGISTRY_SETUP_PROVIDER, provider);
            }
            key.set_u32(REGISTRY_SETUP_PROVIDER_SHA256, 7);
            let loaded = load(&key).expect("inert non-string pin");
            assert!(
                loaded.config.setup_provider_sha256.is_none(),
                "{provider:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn setup_provider_sha256_non_string_with_provider_is_registry_type_im001() {
        let key = setup_key();
        key.set_u32(REGISTRY_SETUP_PROVIDER_SHA256, 7);
        let error = load(&key).expect_err("non-string pin");
        assert!(
            matches!(
                &error,
                ConfigError::RegistryType { value, .. }
                    if *value == "SetupProviderSha256"
            ),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn setup_schema_for_driver_rejects_a_relative_path() {
        // A relative value that would resolve to a valid schema from the test
        // working directory (the `sdk` package root), so removing the
        // absolute-path guard makes this test fail rather than silently pass.
        let resolvable = std::env::current_dir()
            .expect("test working directory")
            .join("../config/setup-schema.json");
        assert!(resolvable.is_file(), "{}", resolvable.display());
        let key = TestDriverKey::new();
        key.set(REGISTRY_SETUP_SCHEMA, "../config/setup-schema.json");
        assert!(
            setup_schema_for_driver(Some("flex-odbc")).is_none(),
            "a relative SetupSchema is rejected, never resolved against the process CWD"
        );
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
        let key = grpc_key();
        key.set("IpcMode", "socket");
        key.set_u32("IpcModeDword", 7);
        key.set("TransportToken", "literal-secret");
        key.set("TransportTokenEnv", "FLEX_TOKEN");
        let loaded = load(&key).expect("unknown values are ignored");
        assert_eq!(
            loaded.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://127.0.0.1:443").expect("parse"))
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
            "protocol.type=protobuf\ntransport.endpoint=https://127.0.0.1:443\n",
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
        let loaded = load(&grpc_key()).expect("load");
        assert_eq!(
            loaded.base,
            platform::current_module_dir().unwrap_or_default()
        );
    }

    #[cfg(windows)]
    #[test]
    fn missing_registry_value_names_the_property_and_key() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
        let error = load(&key).expect_err("missing protocol");
        let message = error.to_string();
        assert!(message.contains("protocol.type"), "{message}");
        assert!(message.contains("HKCU\\"), "{message}");
        assert!(message.contains(key.path()), "{message}");
        assert_eq!(error.sql_state(), "IM001");
    }

    #[cfg(windows)]
    #[test]
    fn test_key_is_removed_when_dropped() {
        let path = {
            let key = TestDriverKey::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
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
    fn load_for_driver_reads_endpoint_and_setup_from_the_resolved_key() {
        let key = TestDriverKey::new();
        let driver = key.create_subkey("Sample Driver");
        for (name, value) in [
            (REGISTRY_PROTOCOL_TYPE, "protobuf"),
            (REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443"),
            (REGISTRY_TRANSPORT_TOKEN_FILE, "token"),
            (REGISTRY_SETUP_SCHEMA, r"C:\setup\schema.json"),
            (REGISTRY_SETUP_PROVIDER, r"C:\setup\provider.exe"),
        ] {
            platform::registry::write_string(&driver, name, value).expect("write value");
        }

        let loaded = load_named(&key, "Sample Driver").expect("load");
        assert_eq!(
            loaded.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://127.0.0.1:443").expect("parse"))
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
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set_u32(REGISTRY_TRANSPORT_ENDPOINT, 7);
        let error = load(&key).expect_err("non-string");
        assert!(matches!(error, ConfigError::RegistryType { .. }));
        assert_eq!(error.sql_state(), "IM001");
    }

    #[test]
    fn idle_timeout_absent_or_empty_is_the_default() {
        assert_eq!(
            parse_idle_timeout(None).expect("absent"),
            Some(DEFAULT_TRANSPORT_IDLE_TIMEOUT)
        );
        assert_eq!(
            parse_idle_timeout(Some("")).expect("empty"),
            Some(DEFAULT_TRANSPORT_IDLE_TIMEOUT)
        );
        assert_eq!(
            parse_idle_timeout(Some("   ")).expect("blank"),
            Some(DEFAULT_TRANSPORT_IDLE_TIMEOUT)
        );
    }

    #[test]
    fn idle_timeout_zero_disables_and_a_value_is_milliseconds() {
        assert_eq!(parse_idle_timeout(Some("0")).expect("zero"), None);
        assert_eq!(
            parse_idle_timeout(Some("1500")).expect("milliseconds"),
            Some(Duration::from_millis(1500))
        );
    }

    #[test]
    fn idle_timeout_negative_non_numeric_or_overflow_is_im001() {
        for value in ["-1", "not-a-number", "999999999999999999999999"] {
            let error = parse_idle_timeout(Some(value)).expect_err(value);
            assert!(matches!(error, ConfigError::InvalidIdleTimeout { .. }));
            assert_eq!(error.sql_state(), "IM001");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_idle_timeout_is_read_with_the_rest_of_the_configuration() {
        let temp = tempfile::tempdir().expect("tempdir");
        let token = temp.path().join("token");
        std::fs::write(&token, b"idle-timeout-token\n").expect("write the token");
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        key.set(REGISTRY_TRANSPORT_IDLE_TIMEOUT, "250");
        let loaded = load(&key).expect("config");
        assert_eq!(
            loaded.config.transport_idle_timeout,
            Some(Duration::from_millis(250))
        );
        let plan = loaded.config.grpc_client_plan(temp.path()).expect("plan");
        assert_eq!(plan.idle_timeout, Some(Duration::from_millis(250)));
    }

    #[cfg(windows)]
    #[test]
    fn sqlgetinfo_name_and_prefix_match_ascii_case_insensitively() {
        let lower = grpc_key();
        lower.set("sqlgetinfo.sql_group_by", "1");
        assert_eq!(
            load(&lower).expect("load").config.info_overrides,
            vec![(SQL_GROUP_BY, InfoValue::SmallInt(1))]
        );

        let upper = grpc_key();
        upper.set("SQLGETINFO.SQL_MAX_COLUMNS_IN_SELECT", "7");
        assert_eq!(
            load(&upper).expect("load").config.info_overrides,
            vec![(SQL_MAX_COLUMNS_IN_SELECT, InfoValue::SmallInt(7))]
        );
    }

    #[cfg(windows)]
    #[test]
    fn malformed_numeric_payloads_fall_back() {
        for value in ["abc", "-1", " 1", "1 ", "0x10", "+1", ""] {
            let key = grpc_key();
            key.set("SqlGetInfo.SQL_GROUP_BY", value);
            let loaded = load(&key).expect("load");
            assert!(
                loaded.config.info_overrides.is_empty(),
                "malformed {value:?} must leave the built-in default"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn yes_no_payload_accepts_only_uppercase_y_or_n() {
        for value in ["y", "n", "yes", "1", ""] {
            let key = grpc_key();
            key.set("SqlGetInfo.SQL_COLUMN_ALIAS", value);
            let loaded = load(&key).expect("load");
            assert!(
                loaded.config.info_overrides.is_empty(),
                "{value:?} must leave the built-in default"
            );
        }
        for value in ["Y", "N"] {
            let key = grpc_key();
            key.set("SqlGetInfo.SQL_COLUMN_ALIAS", value);
            assert_eq!(
                load(&key).expect("load").config.info_overrides,
                vec![(SQL_COLUMN_ALIAS, InfoValue::Text(value.to_owned()))]
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn character_payload_is_literal_text() {
        let key = grpc_key();
        key.set("SqlGetInfo.SQL_CATALOG_TERM", "katalog");
        key.set("SqlGetInfo.SQL_DRIVER_ODBC_VER", "03.60");
        assert_eq!(
            load(&key).expect("load").config.info_overrides,
            vec![
                (SQL_CATALOG_TERM, InfoValue::Text("katalog".to_owned())),
                (SQL_DRIVER_ODBC_VER, InfoValue::Text("03.60".to_owned())),
            ]
        );

        let empty = grpc_key();
        empty.set("SqlGetInfo.SQL_CATALOG_TERM", "");
        assert!(load(&empty).expect("load").config.info_overrides.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn conflicting_alias_spellings_fall_back() {
        let conflicting = grpc_key();
        conflicting.set("SqlGetInfo.SQL_MAX_CONCURRENT_ACTIVITIES", "2");
        conflicting.set("SqlGetInfo.SQL_ACTIVE_STATEMENTS", "3");
        assert!(
            load(&conflicting)
                .expect("load")
                .config
                .info_overrides
                .is_empty()
        );

        let agreeing = grpc_key();
        agreeing.set("SqlGetInfo.SQL_MAX_CONCURRENT_ACTIVITIES", "2");
        agreeing.set("SqlGetInfo.SQL_ACTIVE_STATEMENTS", "2");
        assert_eq!(
            load(&agreeing).expect("load").config.info_overrides,
            vec![(SQL_MAX_CONCURRENT_ACTIVITIES, InfoValue::SmallInt(2))]
        );

        let malformed = grpc_key();
        malformed.set("SqlGetInfo.SQL_MAX_CONCURRENT_ACTIVITIES", "2");
        malformed.set("SqlGetInfo.SQL_ACTIVE_STATEMENTS", "two");
        assert!(
            load(&malformed)
                .expect("load")
                .config
                .info_overrides
                .is_empty()
        );

        let terms = grpc_key();
        terms.set("SqlGetInfo.SQL_CATALOG_TERM", "katalog");
        terms.set("SqlGetInfo.SQL_QUALIFIER_TERM", "catalog");
        assert!(
            load(&terms).expect("load").config.info_overrides.is_empty(),
            "the built-in term is {SQL_CATALOG_TERM} but the spellings disagree"
        );

        let equal_terms = grpc_key();
        equal_terms.set("SqlGetInfo.SQL_CATALOG_TERM", "katalog");
        equal_terms.set("SqlGetInfo.SQL_QUALIFIER_TERM", "katalog");
        assert_eq!(
            load(&equal_terms).expect("load").config.info_overrides,
            vec![(SQL_CATALOG_TERM, InfoValue::Text("katalog".to_owned()))]
        );
    }

    #[cfg(windows)]
    #[test]
    fn info_overrides_alone_do_not_make_the_key_usable() {
        let key = TestDriverKey::new();
        key.set("SqlGetInfo.SQL_GROUP_BY", "1");
        let error = load(&key).expect_err("overrides are not connection configuration");
        assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_absent_defaults_tsql() {
        let loaded = load(&grpc_key()).expect("load");
        assert_eq!(loaded.config.sql_dialect, SqlDialect::Tsql);
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_empty_defaults_tsql() {
        for raw in ["", "   ", "\t\n"] {
            let key = grpc_key();
            key.set(REGISTRY_SQL_DIALECT, raw);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.sql_dialect, SqlDialect::Tsql, "{raw:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_unknown_is_invalid_sql_dialect_im001() {
        let key = grpc_key();
        key.set(REGISTRY_SQL_DIALECT, "oracle");
        let error = load(&key).expect_err("unknown dialect");
        assert!(
            matches!(&error, ConfigError::InvalidSqlDialect { value } if value == "oracle"),
            "{error}"
        );
        assert_eq!(error.sql_state(), "IM001");
        let display = error.to_string();
        assert!(display.contains("oracle"), "{display}");
        assert!(display.contains("tsql"), "{display}");
        assert!(display.contains("postgres"), "{display}");
        assert!(display.contains("ansi"), "{display}");
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_postgres_selects_postgres() {
        let postgres = grpc_key();
        postgres.set(REGISTRY_SQL_DIALECT, "postgres");
        assert_eq!(
            load(&postgres).expect("load").config.sql_dialect,
            SqlDialect::Postgres
        );
        let ansi = grpc_key();
        ansi.set(REGISTRY_SQL_DIALECT, "Ansi");
        assert_eq!(
            load(&ansi).expect("load").config.sql_dialect,
            SqlDialect::Ansi
        );
    }

    #[cfg(windows)]
    #[test]
    fn sql_dialect_alone_does_not_make_the_key_usable() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_SQL_DIALECT, "postgres");
        let error = load(&key).expect_err("SqlDialect is not connection configuration");
        assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
        assert_eq!(error.sql_state(), "IM002");
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_ansi_selects_ansi() {
        for raw in ["ansi", "ANSI", "Ansi", " ansi "] {
            let key = grpc_key();
            key.set(REGISTRY_SQL_DIALECT, raw);
            assert_eq!(
                load(&key).expect("load").config.sql_dialect,
                SqlDialect::Ansi,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn sql_dialect_parse_ansi_variants() {
        for raw in ["ansi", "ANSI", "Ansi", " ansi "] {
            assert_eq!(SqlDialect::parse(raw), Some(SqlDialect::Ansi), "{raw:?}");
        }
        for raw in ["ansi2", "oracle"] {
            assert_eq!(SqlDialect::parse(raw), None, "{raw:?}");
            let error = ConfigError::InvalidSqlDialect {
                value: raw.to_owned(),
            };
            assert_eq!(error.sql_state(), "IM001", "{raw:?}");
        }
    }

    #[test]
    fn config_error_sql_state_im001() {
        let error = ConfigError::InvalidSqlDialect {
            value: "oracle".to_owned(),
        };
        assert_eq!(error.sql_state(), "IM001");
        assert_eq!(
            error.to_string(),
            "invalid SqlDialect 'oracle': expected tsql, postgres, or ansi"
        );
        assert!(format!("{error:?}").contains("oracle"));
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_file_absent_or_empty_disables_trace() {
        for raw in [None, Some(""), Some("   "), Some("\t")] {
            let key = grpc_key();
            if let Some(raw) = raw {
                key.set(REGISTRY_TRACE_FILE, raw);
            }
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.trace_file, None, "{raw:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_file_absolute_is_kept() {
        let key = grpc_key();
        let path = r"C:\trace\flex-odbc.log";
        key.set(REGISTRY_TRACE_FILE, path);
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.trace_file, Some(PathBuf::from(path)));
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_file_relative_resolves_against_base() {
        let key = grpc_key();
        key.set(REGISTRY_TRACE_FILE, "logs\\trace.log");
        let loaded = load(&key).expect("load");
        assert_eq!(
            loaded.config.trace_file,
            Some(loaded.base.join("logs\\trace.log"))
        );
        assert_ne!(
            loaded.config.trace_file,
            Some(
                std::env::current_dir()
                    .expect("cwd")
                    .join("logs\\trace.log")
            ),
            "the process CWD is never the base"
        );
    }

    #[test]
    fn registry_trace_file_relative_with_empty_base_disables_trace() {
        assert_eq!(
            resolve_trace_file(Some(PathBuf::from("trace.log")), Path::new("")),
            None
        );
        assert_eq!(
            resolve_trace_file(Some(PathBuf::from(r"C:\trace.log")), Path::new("")),
            Some(PathBuf::from(r"C:\trace.log"))
        );
        assert_eq!(resolve_trace_file(None, Path::new(r"C:\dll")), None);
        assert_eq!(
            resolve_trace_file(Some(PathBuf::from("trace.log")), Path::new(r"C:\dll")),
            Some(PathBuf::from(r"C:\dll").join("trace.log"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_max_bytes_absent_empty_invalid_or_non_positive_is_default() {
        for raw in [
            None,
            Some(""),
            Some("   "),
            Some("abc"),
            Some("-1"),
            Some("0"),
        ] {
            let key = grpc_key();
            if let Some(raw) = raw {
                key.set(REGISTRY_TRACE_MAX_BYTES, raw);
            }
            let loaded = load(&key).expect("load");
            assert_eq!(
                loaded.config.trace_max_bytes,
                crate::trace::DEFAULT_TRACE_MAX_BYTES,
                "{raw:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_max_bytes_below_1024_is_clamped_to_1024() {
        for raw in ["1", "1023", "1024"] {
            let key = grpc_key();
            key.set(REGISTRY_TRACE_MAX_BYTES, raw);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.trace_max_bytes, 1024, "{raw}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_max_bytes_above_1_gib_is_clamped_to_1_gib() {
        for raw in ["1073741825", "999999999999", "1073741824"] {
            let key = grpc_key();
            key.set(REGISTRY_TRACE_MAX_BYTES, raw);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.trace_max_bytes, 1_073_741_824, "{raw}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_max_bytes_valid_value_is_used() {
        for (raw, expected) in [("4096", 4096), ("10485760", 10_485_760)] {
            let key = grpc_key();
            key.set(REGISTRY_TRACE_MAX_BYTES, raw);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.trace_max_bytes, expected, "{raw}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_values_do_not_count_as_connection_values() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRACE_FILE, r"C:\trace.log");
        key.set(REGISTRY_TRACE_MAX_BYTES, "4096");
        let error = load(&key).expect_err("trace values are not connection values");
        assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
        assert_eq!(error.sql_state(), "IM002");

        let key = grpc_key();
        key.set(REGISTRY_TRACE_FILE, r"C:\trace.log");
        key.set(REGISTRY_TRACE_MAX_BYTES, "4096");
        let loaded = load(&key).expect("a connection value plus trace values loads");
        assert_eq!(
            loaded.config.trace_file,
            Some(PathBuf::from(r"C:\trace.log"))
        );
        assert_eq!(loaded.config.trace_max_bytes, 4096);
    }

    #[cfg(windows)]
    #[test]
    fn registry_malformed_trace_max_bytes_never_causes_im001() {
        let key = grpc_key();
        key.set(REGISTRY_TRACE_MAX_BYTES, "not-a-number");
        let loaded = load(&key).expect("a malformed TraceMaxBytes never fails configuration");
        assert_eq!(
            loaded.config.trace_max_bytes,
            crate::trace::DEFAULT_TRACE_MAX_BYTES
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_values_are_read_with_the_driver_config() {
        let key = grpc_key();
        key.set(REGISTRY_TRACE_FILE, r"C:\trace\first.log");
        key.set(REGISTRY_TRACE_MAX_BYTES, "4096");
        let first = load(&key).expect("load");
        assert_eq!(
            first.config.trace_file,
            Some(PathBuf::from(r"C:\trace\first.log"))
        );
        assert_eq!(first.config.trace_max_bytes, 4096);

        key.set(REGISTRY_TRACE_FILE, r"C:\trace\second.log");
        key.set(REGISTRY_TRACE_MAX_BYTES, "8192");
        let second = load(&key).expect("load");
        assert_eq!(
            second.config.trace_file,
            Some(PathBuf::from(r"C:\trace\second.log"))
        );
        assert_eq!(second.config.trace_max_bytes, 8192);
        // The earlier loaded configuration is unchanged.
        assert_eq!(
            first.config.trace_file,
            Some(PathBuf::from(r"C:\trace\first.log"))
        );
        assert_eq!(first.config.trace_max_bytes, 4096);
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_file_is_not_a_dsn_or_connection_string_value() {
        let key = grpc_key();
        let loaded = load(&key).expect("load");
        assert_eq!(loaded.config.trace_file, None);
        let connection =
            crate::connstr::ConnectionString::parse("DRIVER=flex-odbc;TraceFile=trace.log")
                .expect("parse");
        assert_eq!(connection.get("TraceFile"), Some("trace.log"));
        assert_eq!(
            loaded.config.trace_file, None,
            "a connection-string TraceFile does not enable tracing"
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_trace_file_is_not_an_environment_variable() {
        let previous = std::env::var_os("FLEX_ODBC_TRACE_FILE");
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var("FLEX_ODBC_TRACE_FILE", r"C:\trace\env.log") };
        let loaded = load(&grpc_key());
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var("FLEX_ODBC_TRACE_FILE", value),
                None => std::env::remove_var("FLEX_ODBC_TRACE_FILE"),
            }
        }
        let loaded = loaded.expect("load");
        assert_eq!(
            loaded.config.trace_file, None,
            "FLEX_ODBC_TRACE_FILE does not populate TraceFile"
        );
    }

    #[cfg(windows)]
    fn second_key(base: &TestDriverKey, name: &str, endpoint: &str) -> platform::registry::Key {
        let subkey = base.create_subkey(name);
        for (value_name, value) in [
            (REGISTRY_PROTOCOL_TYPE, "protobuf"),
            (REGISTRY_TRANSPORT_ENDPOINT, endpoint),
            (REGISTRY_TRANSPORT_TOKEN_FILE, "token"),
        ] {
            platform::registry::write_string(&subkey, value_name, value).expect("write value");
        }
        subkey
    }

    #[test]
    fn select_driver_identifier_prefers_explicit_and_treats_blank_as_absent() {
        assert_eq!(
            select_driver_identifier(Some("Explicit"), Some("DSN")),
            Some("Explicit")
        );
        assert_eq!(
            select_driver_identifier(Some("  "), Some("DSN")),
            Some("DSN")
        );
        assert_eq!(select_driver_identifier(Some(""), Some("  ")), None);
        assert_eq!(select_driver_identifier(None, None), None);
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_defaults_to_flex_odbc_for_absent_or_blank() {
        let key = TestDriverKey::new();
        for identifier in [None, Some(""), Some("   ")] {
            let location = RegistryLocation::resolve(key.base(), identifier).expect("resolve");
            assert_eq!(
                location.path,
                key.base().subkey(DRIVER_NAME),
                "{identifier:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_matches_a_direct_subkey_name() {
        let key = TestDriverKey::new();
        let _alt = key.create_subkey("Alt Driver");
        let location = RegistryLocation::resolve(key.base(), Some("Alt Driver")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Alt Driver"));
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_matches_a_path_like_identifier_to_the_driver_value() {
        let key = TestDriverKey::new();
        let alt = key.create_subkey("Alt Driver");
        platform::registry::write_string(&alt, "Driver", r"C:\Drivers\alt.dll")
            .expect("write Driver");
        let location =
            RegistryLocation::resolve(key.base(), Some(r"C:\Drivers\alt.dll")).expect("resolve");
        assert_eq!(location.path, key.base().subkey("Alt Driver"));
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_path_match_is_case_insensitive_and_normalizes_slashes() {
        let key = TestDriverKey::new();
        let alt = key.create_subkey("Alt Driver");
        platform::registry::write_string(&alt, "Driver", r"C:\Drivers\alt.dll")
            .expect("write Driver");
        for identifier in [
            r"c:\drivers\ALT.DLL",
            "C:/Drivers/alt.dll",
            "c:/DRIVERS/Alt.DLL",
        ] {
            let location =
                RegistryLocation::resolve(key.base(), Some(identifier)).expect("resolve");
            assert_eq!(
                location.path,
                key.base().subkey("Alt Driver"),
                "{identifier}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_falls_back_to_flex_odbc_for_an_unregistered_identifier() {
        let key = TestDriverKey::new();
        for identifier in ["Unknown Driver", r"C:\Drivers\missing.dll", "missing.dll"] {
            let location =
                RegistryLocation::resolve(key.base(), Some(identifier)).expect("resolve");
            assert_eq!(
                location.path,
                key.base().subkey(DRIVER_NAME),
                "{identifier}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn resolve_driver_key_canonicalizes_the_subkey_name_case_insensitively() {
        let key = TestDriverKey::new();
        let _alt = second_key(&key, "Flex-Odbc-Alt", "https://127.0.0.1:443");
        let upper = RegistryLocation::resolve(key.base(), Some("FLEX-ODBC-ALT")).expect("upper");
        let lower = RegistryLocation::resolve(key.base(), Some("flex-odbc-alt")).expect("lower");
        assert_eq!(upper.path, key.base().subkey("Flex-Odbc-Alt"));
        assert_eq!(lower.path, upper.path);
        assert_eq!(upper.key(), lower.key());
    }

    #[cfg(windows)]
    #[test]
    fn load_by_resolved_location_reads_the_subkey_without_re_resolving() {
        let key = grpc_key();
        let alt = second_key(&key, "Alt Driver", "https://127.0.0.1:8443");
        let location = RegistryLocation::resolve(key.base(), Some("Alt Driver")).expect("resolve");
        let loaded = DriverConfig::load_by_resolved_location(&location).expect("load");
        assert_eq!(
            loaded.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://127.0.0.1:8443").expect("parse"))
        );
        assert_eq!(loaded.config.driver_key, location.display());
        assert_eq!(
            loaded.config.transport_endpoint,
            DriverConfig::load_for_driver_in(key.base(), Some("Alt Driver"))
                .expect("named load")
                .config
                .transport_endpoint
        );
        drop(alt);
    }

    #[cfg(windows)]
    #[test]
    fn load_for_driver_reads_the_named_key_and_falls_back_to_flex_odbc() {
        let key = TestDriverKey::new();
        for (name, value) in [
            (REGISTRY_PROTOCOL_TYPE, "protobuf"),
            (REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443"),
            (REGISTRY_TRANSPORT_TOKEN_FILE, "token"),
        ] {
            key.set(name, value);
        }
        let _alt = second_key(&key, "flex-odbc-alt", "https://127.0.0.1:8443");

        let alt = load_named(&key, "flex-odbc-alt").expect("alt");
        assert_eq!(
            alt.config.transport_endpoint,
            Some(TransportEndpoint::parse("https://127.0.0.1:8443").expect("parse"))
        );
        for identifier in [None, Some(""), Some("   "), Some("unknown")] {
            let loaded = DriverConfig::load_for_driver_in(key.base(), identifier).expect("default");
            assert_eq!(
                loaded.config.transport_endpoint,
                Some(TransportEndpoint::parse("https://127.0.0.1:443").expect("parse")),
                "{identifier:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn driver_key_configuration_is_snapshotted_at_env_alloc_for_default_and_first_session_for_non_default()
     {
        use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
        use flex_odbc_proto::tonic::codegen::async_trait;
        use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
        use flex_odbc_proto::{
            HelloResponse, OperationResponse, Request, Response, request, response,
        };

        use crate::ipc::PROTOCOL_VERSION;
        use crate::ipc::grpc::test_support::TestServer;
        use crate::ipc::trust_roots::TrustRootsGuard;
        use crate::odbc::SQL_GROUP_BY;
        use crate::odbc::handles::Environment;
        use crate::test_certs::TlsIdentity;

        struct OkServer;

        #[async_trait]
        impl SidecarService for OkServer {
            async fn call(
                &self,
                request: TonicRequest<Request>,
            ) -> Result<TonicResponse<Response>, Status> {
                let request = request.into_inner();
                let request_id = request.request_id;
                let body = match request.body {
                    Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                        version: PROTOCOL_VERSION,
                        ..Default::default()
                    }),
                    _ => response::Body::Operation(OperationResponse {
                        success: true,
                        connection_id: 1,
                        ..Default::default()
                    }),
                };
                Ok(TonicResponse::new(Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id,
                    body: Some(body),
                }))
            }
        }

        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(OkServer, &identity, false);
        let _roots = TrustRootsGuard::install(identity.ca_cert.as_bytes()).expect("trust roots");
        let temp = tempfile::tempdir().expect("tempdir");
        let token = temp.path().join("token");
        std::fs::write(&token, b"snapshot-token\n").expect("write token");

        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_TRANSPORT_ENDPOINT, server.endpoint());
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost");
        key.set("SqlGetInfo.SQL_GROUP_BY", "1");

        let first = Environment::new();
        assert!(matches!(
            first.establish_sidecar().expect("establish"),
            crate::odbc::handles::EnvReady::Connected
        ));
        assert_eq!(
            first.default_session().info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
        key.set("SqlGetInfo.SQL_GROUP_BY", "2");
        assert_eq!(
            first.default_session().info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1)),
            "the default session keeps its snapshot after a registry edit"
        );
        let second = Environment::new();
        assert!(matches!(
            second.establish_sidecar().expect("establish"),
            crate::odbc::handles::EnvReady::Connected
        ));
        assert_eq!(
            second.default_session().info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(2))
        );

        let alt = second_key(&key, "flex-odbc-alt", server.endpoint());
        platform::registry::write_string(&alt, REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost")
            .expect("tls name");
        platform::registry::write_string(
            &alt,
            REGISTRY_TRANSPORT_TOKEN_FILE,
            &token.display().to_string(),
        )
        .expect("token");
        platform::registry::write_string(&alt, "SqlGetInfo.SQL_GROUP_BY", "3").expect("override");
        let location =
            RegistryLocation::resolve_production(Some("flex-odbc-alt")).expect("location");
        let env = Environment::new();
        let session = env.session_for_location(&location).expect("alt session");
        assert_eq!(
            session.info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(3))
        );
        platform::registry::write_string(&alt, "SqlGetInfo.SQL_GROUP_BY", "4").expect("override");
        let same = env.session_for_location(&location).expect("cached session");
        assert!(std::sync::Arc::ptr_eq(&session, &same));
        assert_eq!(
            same.info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(3)),
            "the established session keeps its snapshot"
        );
        let later = Environment::new();
        let later_session = later
            .session_for_location(&location)
            .expect("later session");
        assert_eq!(
            later_session.info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(4))
        );
    }

    #[cfg(windows)]
    mod launch {
        use super::*;
        use crate::platform::security::long_temp_path;

        /// An absolute path that exists and is a file, with a protected DACL
        /// granting full access to the object owner (OWNER RIGHTS), which the
        /// launch check accepts. The temp directory stays alive for the test
        /// process, and every call returns the same path.
        fn executable() -> String {
            static EXECUTABLE: std::sync::OnceLock<(tempfile::TempDir, String)> =
                std::sync::OnceLock::new();
            EXECUTABLE
                .get_or_init(|| {
                    let temp = tempfile::tempdir().expect("tempdir");
                    let path = long_temp_path(temp.path()).join("sidecar.exe");
                    std::fs::write(&path, b"").expect("write");
                    assert!(crate::platform::security::set_test_dacl(
                        &path,
                        "D:P(A;;FA;;;OW)"
                    ));
                    (temp, path.display().to_string())
                })
                .1
                .clone()
        }

        /// A launch-mode key with a token credential and no launch arguments.
        /// It writes no `TransportEndpoint`.
        fn launch_key() -> TestDriverKey {
            let key = TestDriverKey::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &executable());
            key
        }

        /// Write a readable token file and return its path.
        fn token_file(temp: &tempfile::TempDir) -> String {
            let path = temp.path().join("token");
            std::fs::write(&path, b"launch-token\n").expect("write the token");
            path.display().to_string()
        }

        fn assert_im001(error: &ConfigError) {
            assert_eq!(error.sql_state(), "IM001", "{error}");
        }

        #[test]
        fn launch_absent_is_off() {
            let loaded = load(&grpc_key()).expect("load");
            assert!(loaded.config.sidecar_launch_executable.is_none());
            assert!(loaded.config.sidecar_launch_args.is_none());
            assert!(loaded.config.sidecar_launch_timeout.is_none());
            assert!(loaded.config.sidecar_idle_timeout.is_none());
        }

        #[test]
        fn launch_empty_is_off() {
            for raw in ["", "   ", "\t"] {
                let key = grpc_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, raw);
                key.set(REGISTRY_SIDECAR_LAUNCH_ARGS, "--flag");
                key.set(REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "abc");
                key.set(REGISTRY_SIDECAR_IDLE_TIMEOUT, "abc");
                let loaded = load(&key).expect("load");
                assert!(loaded.config.sidecar_launch_executable.is_none(), "{raw:?}");
                assert!(loaded.config.sidecar_launch_args.is_none(), "{raw:?}");
                assert!(loaded.config.sidecar_launch_timeout.is_none(), "{raw:?}");
                assert!(loaded.config.sidecar_idle_timeout.is_none(), "{raw:?}");
            }
        }

        #[test]
        fn launch_relative_path_is_im001() {
            for raw in ["sidecar.exe", ".\\sidecar.exe", "C:relative\\sidecar.exe"] {
                let key = grpc_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, raw);
                let error = load(&key).expect_err("relative executable");
                assert!(matches!(error, ConfigError::InvalidLaunchPath { .. }));
                assert_im001(&error);
            }
        }

        #[test]
        fn launch_missing_file_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let raw = temp.path().join("missing.exe").display().to_string();
            let key = grpc_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &raw);
            let error = load(&key).expect_err("missing executable");
            assert!(matches!(error, ConfigError::InvalidLaunchPath { .. }));
            assert_im001(&error);
        }

        #[test]
        fn launch_directory_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let raw = temp.path().display().to_string();
            let key = grpc_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &raw);
            let error = load(&key).expect_err("directory executable");
            assert!(matches!(error, ConfigError::InvalidLaunchPath { .. }));
            assert_im001(&error);
        }

        #[test]
        fn launch_accepts_an_absolute_existing_file() {
            let path = executable();
            let loaded = load(&launch_key()).expect("load");
            assert_eq!(
                loaded.config.sidecar_launch_executable,
                Some(PathBuf::from(&path))
            );
        }

        #[test]
        fn registry_trace_file_is_read_in_launch_and_non_launch_modes() {
            let launch = launch_key();
            launch.set(REGISTRY_TRACE_FILE, r"C:\trace\launch.log");
            launch.set(REGISTRY_TRACE_MAX_BYTES, "4096");
            let loaded = load(&launch).expect("launch load");
            assert_eq!(
                loaded.config.trace_file,
                Some(PathBuf::from(r"C:\trace\launch.log"))
            );
            assert_eq!(loaded.config.trace_max_bytes, 4096);

            let grpc = grpc_key();
            grpc.set(REGISTRY_TRACE_FILE, r"C:\trace\grpc.log");
            grpc.set(REGISTRY_TRACE_MAX_BYTES, "8192");
            let loaded = load(&grpc).expect("non-launch load");
            assert_eq!(
                loaded.config.trace_file,
                Some(PathBuf::from(r"C:\trace\grpc.log"))
            );
            assert_eq!(loaded.config.trace_max_bytes, 8192);
        }

        #[test]
        fn launch_args_are_kept_verbatim() {
            let args = "--flag \"a b\" & x";
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_ARGS, args);
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.sidecar_launch_args.as_deref(), Some(args));
        }

        #[test]
        fn launch_args_are_optional() {
            // Absent args: no `SidecarLaunchArgs` value at all.
            let absent = TestDriverKey::new();
            absent.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            absent.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
            absent.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &executable());
            let loaded = load(&absent).expect("absent args load");
            assert!(loaded.config.sidecar_launch_args.is_none());

            for raw in ["", "   "] {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_ARGS, raw);
                let loaded = load(&key).expect(raw);
                assert!(loaded.config.sidecar_launch_args.is_none(), "{raw:?}");
            }
        }

        #[test]
        fn launch_args_reject_bind_and_port_placeholder() {
            for args in [
                "--bind 127.0.0.1:8443",
                "--bind=127.0.0.1:8443",
                "-bind localhost:8443",
                "--flag --bind",
                "--flag {port}",
            ] {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_ARGS, args);
                let error = load(&key).expect_err(args);
                assert!(
                    matches!(error, ConfigError::InvalidLaunchArgs { .. }),
                    "{args}: {error}"
                );
                assert_im001(&error);
            }
        }

        #[test]
        fn launch_path_accepts_an_own_user_write_ace() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = long_temp_path(temp.path()).join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)"
            ));
            let key = launch_key();
            key.set(
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &path.display().to_string(),
            );
            let loaded = load(&key).expect("own-user DACL accepted");
            assert_eq!(loaded.config.sidecar_launch_executable, Some(path));
        }

        #[test]
        fn launch_path_accepts_a_foreign_read_execute_ace() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = long_temp_path(temp.path()).join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)(A;;FRFX;;;WD)"
            ));
            let key = launch_key();
            key.set(
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &path.display().to_string(),
            );
            let loaded = load(&key).expect("foreign read/execute DACL accepted");
            assert_eq!(loaded.config.sidecar_launch_executable, Some(path));
        }

        #[test]
        fn launch_path_refuses_another_principals_write_ace() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = long_temp_path(temp.path()).join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)(A;;FA;;;WD)"
            ));
            let key = launch_key();
            key.set(
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &path.display().to_string(),
            );
            let error = load(&key).expect_err("another principal's write ACE");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { reason, .. }
                        if *reason == "the file grants write access to another principal"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_path_refuses_a_foreign_object_ace() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = long_temp_path(temp.path()).join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)(OA;;FA;;;WD)"
            ));
            let key = launch_key();
            key.set(
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &path.display().to_string(),
            );
            let error = load(&key).expect_err("foreign object write ACE");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { reason, .. }
                        if *reason == "the file grants write access to another principal"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_path_refuses_a_null_dacl() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = long_temp_path(temp.path()).join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:NO_ACCESS_CONTROL"
            ));
            let key = launch_key();
            key.set(
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &path.display().to_string(),
            );
            let error = load(&key).expect_err("null DACL");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { reason, .. }
                        if *reason == "the file's access control could not be verified"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        /// Build `root/app/sidecar.exe` inside a user-owned tempdir, with an
        /// accepted OWNER RIGHTS file DACL. The tempdir must outlive the paths.
        fn temp_launch_tree() -> (tempfile::TempDir, PathBuf, PathBuf) {
            let temp = tempfile::tempdir().expect("tempdir");
            let parent = long_temp_path(temp.path()).join("app");
            std::fs::create_dir(&parent).expect("create the parent");
            let path = parent.join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)"
            ));
            (temp, parent, path)
        }

        #[test]
        fn launch_path_refuses_a_writable_immediate_parent() {
            let (_temp, parent, path) = temp_launch_tree();
            assert!(crate::platform::security::set_test_dacl(
                &parent,
                "D:P(A;;FA;;;OW)(A;;FA;;;WD)"
            ));
            let raw = path.display().to_string();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &raw);
            let error = load(&key).expect_err("writable immediate parent");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { value, reason }
                        if value == &raw
                            && *reason == "the directory grants write access to another principal"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_path_refuses_a_writable_ancestor() {
            let temp = tempfile::tempdir().expect("tempdir");
            let ancestor = long_temp_path(temp.path()).join("ancestor");
            let parent = ancestor.join("app");
            std::fs::create_dir_all(&parent).expect("create the tree");
            let path = parent.join("sidecar.exe");
            std::fs::write(&path, b"").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)"
            ));
            assert!(crate::platform::security::set_test_dacl(
                &ancestor,
                "D:P(A;;FA;;;OW)(A;;FA;;;WD)"
            ));
            let raw = path.display().to_string();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &raw);
            let error = load(&key).expect_err("writable ancestor");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { value, reason }
                        if value == &raw
                            && *reason == "the directory grants write access to another principal"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_path_accepts_a_user_owned_tempdir_tree_and_drops_the_guard() {
            let (_temp, _parent, path) = temp_launch_tree();
            let raw = path.display().to_string();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &raw);
            let loaded = load(&key).expect("user-owned tree accepted");
            assert_eq!(loaded.config.sidecar_launch_executable, Some(path.clone()));
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("the validation guard is dropped after the check");
        }

        #[test]
        fn recheck_returns_a_guard_that_holds_the_file_open_against_writes() {
            let (_temp, _parent, path) = temp_launch_tree();
            let guard = recheck_launch_path(&path, None).expect("accepted path");
            assert!(
                std::fs::OpenOptions::new().write(true).open(&path).is_err(),
                "the returned guard holds the executable open against writes"
            );
            drop(guard);
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("writing is allowed once the guard is dropped");
        }

        #[test]
        fn recheck_checks_the_sha256_pin_from_the_held_handle() {
            let temp = tempfile::tempdir().expect("tempdir");
            let parent = long_temp_path(temp.path()).join("app");
            std::fs::create_dir(&parent).expect("create the parent");
            let path = parent.join("sidecar.exe");
            std::fs::write(&path, b"abc").expect("write");
            assert!(crate::platform::security::set_test_dacl(
                &path,
                "D:P(A;;FA;;;OW)"
            ));
            let digest = crate::platform::file_sha256(&path).expect("hash the file");
            let guard = recheck_launch_path(&path, Some(digest)).expect("matching pin");
            assert_eq!(guard.sha256().expect("held handle digest"), digest);
            drop(guard);
            let error = match recheck_launch_path(&path, Some([0_u8; 32])) {
                Ok(_) => panic!("a mismatched pin must be refused"),
                Err(error) => error,
            };
            let raw = path.display().to_string();
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { value, reason }
                        if value == &raw
                            && *reason == "the file's SHA-256 does not match SidecarLaunchSha256"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_args_non_string_is_im001() {
            let key = launch_key();
            key.set_u32(REGISTRY_SIDECAR_LAUNCH_ARGS, 7);
            let error = load(&key).expect_err("non-string args");
            assert!(matches!(error, ConfigError::RegistryType { .. }), "{error}");
            assert_im001(&error);
        }

        #[test]
        fn launch_timeout_absent_or_empty_is_10s() {
            let absent = launch_key();
            assert_eq!(
                load(&absent).expect("load").config.sidecar_launch_timeout,
                Some(DEFAULT_SIDECAR_LAUNCH_TIMEOUT)
            );

            let empty = launch_key();
            empty.set(REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "");
            assert_eq!(
                load(&empty).expect("load").config.sidecar_launch_timeout,
                Some(DEFAULT_SIDECAR_LAUNCH_TIMEOUT)
            );
        }

        #[test]
        fn launch_timeout_zero_disables() {
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "0");
            assert!(
                load(&key)
                    .expect("load")
                    .config
                    .sidecar_launch_timeout
                    .is_none()
            );
        }

        #[test]
        fn launch_timeout_negative_or_non_numeric_is_im001() {
            for raw in ["-1", "abc", "1.5", "18446744073709551616"] {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_TIMEOUT, raw);
                let error = load(&key).expect_err("bad launch timeout");
                assert!(matches!(error, ConfigError::InvalidLaunchTimeout { .. }));
                assert_im001(&error);
            }
        }

        #[test]
        fn idle_timeout_absent_or_empty_is_300s() {
            let absent = launch_key();
            assert_eq!(
                load(&absent).expect("load").config.sidecar_idle_timeout,
                Some(DEFAULT_SIDECAR_IDLE_TIMEOUT)
            );

            let empty = launch_key();
            empty.set(REGISTRY_SIDECAR_IDLE_TIMEOUT, "");
            assert_eq!(
                load(&empty).expect("load").config.sidecar_idle_timeout,
                Some(DEFAULT_SIDECAR_IDLE_TIMEOUT)
            );
        }

        #[test]
        fn idle_timeout_zero_disables() {
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_IDLE_TIMEOUT, "0");
            assert!(
                load(&key)
                    .expect("load")
                    .config
                    .sidecar_idle_timeout
                    .is_none()
            );
        }

        #[test]
        fn idle_timeout_negative_or_non_numeric_is_im001() {
            for raw in ["-1", "abc", "1.5", "18446744073709551616"] {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_IDLE_TIMEOUT, raw);
                let error = load(&key).expect_err("bad idle timeout");
                assert!(matches!(error, ConfigError::InvalidLaunchTimeout { .. }));
                assert_im001(&error);
            }
        }

        #[test]
        fn idle_timeout_without_launch_is_inert() {
            let key = grpc_key();
            key.set(REGISTRY_SIDECAR_IDLE_TIMEOUT, "abc");
            let loaded = load(&key).expect("inert idle timeout");
            assert!(loaded.config.sidecar_idle_timeout.is_none());
        }

        #[test]
        fn launch_timeout_without_launch_is_inert() {
            let key = grpc_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "abc");
            let loaded = load(&key).expect("inert launch timeout");
            assert!(loaded.config.sidecar_launch_timeout.is_none());
        }

        #[test]
        fn launch_without_endpoint_loads() {
            let loaded = load(&launch_key()).expect("load");
            assert!(loaded.config.transport_endpoint.is_none());
            assert!(loaded.config.sidecar_launch_executable.is_some());
        }

        #[test]
        fn launch_with_a_valid_endpoint_ignores_it() {
            let temp = tempfile::tempdir().expect("tempdir");
            let key = launch_key();
            key.set(REGISTRY_TRANSPORT_TOKEN_FILE, &token_file(&temp));
            key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://203.0.113.10:443");
            let loaded = load(&key).expect("load");
            assert!(loaded.config.transport_endpoint.is_none());
            let plan = loaded.config.grpc_client_plan(temp.path()).expect("plan");
            assert!(plan.loopback);
            assert_eq!(plan.uri_host, "127.0.0.1");
            assert_eq!(plan.port, 0);
        }

        #[test]
        fn launch_with_a_malformed_endpoint_ignores_it() {
            for endpoint in ["http://127.0.0.1:1/nope?x", "not an endpoint"] {
                let key = launch_key();
                key.set(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
                let loaded = load(&key).expect("load");
                assert!(loaded.config.transport_endpoint.is_none(), "{endpoint}");
            }
        }

        #[test]
        fn launch_with_a_non_string_endpoint_ignores_it() {
            let key = launch_key();
            key.set_u32(REGISTRY_TRANSPORT_ENDPOINT, 7);
            let loaded = load(&key).expect("the endpoint value is not read in launch mode");
            assert!(loaded.config.transport_endpoint.is_none());
        }

        #[test]
        fn launch_requires_no_client_credential() {
            // Launch mode mints its own token and server certificate, so the
            // key carries no credential of any kind.
            let key = TestDriverKey::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &executable());
            let loaded = load(&key).expect("launch needs no credential");
            assert_eq!(loaded.config.grpc_auth, GrpcAuthKeys::default());
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            assert!(plan.token.is_none(), "the token is minted per spawn");
            assert!(plan.cert_pem.is_none());
            assert!(plan.key_pem.is_none());
        }

        #[test]
        fn launch_ignores_a_half_identity() {
            for (cert, key_value) in [(Some("client.pem"), None), (None, Some("client.key"))] {
                let key = TestDriverKey::new();
                key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
                if let Some(cert) = cert {
                    key.set(REGISTRY_TRANSPORT_TLS_CERT, cert);
                }
                if let Some(key_value) = key_value {
                    key.set(REGISTRY_TRANSPORT_TLS_KEY, key_value);
                }
                key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &executable());
                let loaded = load(&key).expect("the transport identity is not read");
                let plan = loaded
                    .config
                    .grpc_client_plan(&loaded.base)
                    .expect("launch plan");
                assert!(plan.cert_pem.is_none(), "{cert:?} {key_value:?}");
                assert!(plan.key_pem.is_none(), "{cert:?} {key_value:?}");
            }
        }

        #[test]
        fn launch_ignores_every_transport_material_and_idle_key() {
            let key = launch_key();
            key.set(REGISTRY_TRANSPORT_ENDPOINT, "not an endpoint");
            key.set(REGISTRY_TRANSPORT_TLS_CERT, r"C:\missing\client.pem");
            key.set(REGISTRY_TRANSPORT_TLS_KEY, r"C:\missing\client.key");
            key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "not a valid name!");
            key.set(REGISTRY_TRANSPORT_TOKEN_FILE, r"C:\missing\token");
            key.set(REGISTRY_TRANSPORT_IDLE_TIMEOUT, "abc");
            let loaded = load(&key).expect("launch mode does not read these values");
            assert!(loaded.config.transport_endpoint.is_none());
            assert!(
                loaded.config.transport_idle_timeout.is_none(),
                "the transport idle close is unread in launch mode"
            );
            assert_eq!(loaded.config.grpc_auth, GrpcAuthKeys::default());
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            assert_eq!(plan.uri_host, "127.0.0.1");
            assert_eq!(plan.port, 0);
            assert!(plan.loopback);
            assert!(plan.cert_pem.is_none());
            assert!(plan.key_pem.is_none());
            assert!(plan.token.is_none());
            assert!(plan.pin.is_none());
            assert!(plan.idle_timeout.is_none());
        }

        #[test]
        fn launch_ignores_a_non_string_transport_idle_timeout() {
            let key = launch_key();
            key.set_u32(REGISTRY_TRANSPORT_IDLE_TIMEOUT, 7);
            let loaded = load(&key).expect("the value is not read in launch mode");
            assert!(loaded.config.transport_idle_timeout.is_none());
        }

        #[test]
        fn launch_ignores_a_configured_server_name() {
            let key = launch_key();
            key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "sidecar.example");
            let loaded = load(&key).expect("load");
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            assert_eq!(
                plan.server_name, "127.0.0.1",
                "the launch dial verifies the pin, not a configured name"
            );
        }

        #[test]
        fn launch_plan_key_is_the_driver_key_only() {
            let loaded = load(&launch_key()).expect("load");
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            let launch = plan.launch.as_ref().expect("launch plan");
            assert_eq!(launch.key.driver, loaded.config.driver_key);
            assert_eq!(plan.uri_host, "127.0.0.1");
            assert_eq!(plan.port, 0);
            assert!(plan.loopback);
        }

        #[test]
        fn launch_dial_plan_carries_the_minted_token_and_pin() {
            let loaded = load(&launch_key()).expect("load");
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            let pin = crate::transport::LaunchPin::new([7_u8; 32]);
            let dial = plan.for_launch_dial(
                4567,
                crate::secret::Secret::new("minted-token".to_owned()),
                pin.clone(),
            );
            assert_eq!(dial.uri_host, "127.0.0.1");
            assert_eq!(dial.port, 4567);
            assert_eq!(dial.server_name, plan.server_name);
            assert_eq!(
                dial.token.as_ref().expect("token").expose().as_str(),
                "minted-token"
            );
            assert_eq!(dial.pin, Some(pin));
            assert!(dial.cert_pem.is_none());
            assert!(dial.key_pem.is_none());
            assert!(dial.idle_timeout.is_none());
            assert_eq!(
                dial.launch.as_ref().map(|launch| &launch.key),
                plan.launch.as_ref().map(|launch| &launch.key)
            );
        }

        #[test]
        fn launch_absent_still_requires_an_endpoint() {
            let key = TestDriverKey::new();
            key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
            key.set(REGISTRY_TRANSPORT_TOKEN_FILE, "token");
            let error = load(&key).expect_err("no endpoint");
            assert!(matches!(
                &error,
                ConfigError::MissingRegistryValue {
                    property: "transport.endpoint",
                    ..
                }
            ));
            assert_im001(&error);
        }

        #[test]
        fn retired_names_do_not_enable_launch() {
            let key = grpc_key();
            key.set("SidecarCommand", &executable());
            key.set("SidecarLaunch", &executable());
            key.set("TransportType", "pipe");
            key.set("IpcTimeoutMs", "5000");
            let loaded = load(&key).expect("retired names are inert");
            assert!(loaded.config.sidecar_launch_executable.is_none());
        }

        #[test]
        fn launch_only_key_is_im001_not_im002() {
            let key = TestDriverKey::new();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &executable());
            let error = load(&key).expect_err("launch-only key");
            assert!(matches!(error, ConfigError::MissingRegistryValue { .. }));
            assert_im001(&error);
        }

        #[test]
        fn whitespace_launch_only_key_is_im002_not_im001() {
            let key = TestDriverKey::new();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, "   ");
            let error = load(&key).expect_err("a whitespace launch is launch-off");
            assert!(matches!(error, ConfigError::NotFound { .. }), "{error}");
            assert_eq!(error.sql_state(), "IM002");
        }

        fn executable_digest() -> [u8; 32] {
            use sha2::{Digest, Sha256};
            let bytes = std::fs::read(executable()).expect("read the executable");
            let digest = Sha256::digest(&bytes);
            let mut out = [0_u8; 32];
            out.copy_from_slice(&digest);
            out
        }

        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|byte| format!("{byte:02x}")).collect()
        }

        #[test]
        fn launch_sha256_constants_match_the_driver_key_names() {
            assert_eq!(REGISTRY_SIDECAR_LAUNCH_SHA256, "SidecarLaunchSha256");
            assert_eq!(PROPERTY_SIDECAR_LAUNCH_SHA256, "sidecar.launch_sha256");
        }

        #[test]
        fn launch_sha256_absent_or_empty_is_no_pin() {
            for raw in [None, Some(""), Some("   "), Some("\t\n")] {
                let key = launch_key();
                if let Some(raw) = raw {
                    key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, raw);
                }
                let loaded = load(&key).expect("load");
                assert!(loaded.config.sidecar_launch_sha256.is_none(), "{raw:?}");
                let plan = loaded
                    .config
                    .grpc_client_plan(&loaded.base)
                    .expect("launch plan");
                assert!(
                    plan.launch.as_ref().expect("launch").sha256.is_none(),
                    "{raw:?}"
                );
            }
        }

        #[test]
        fn launch_sha256_accepts_upper_and_lower_hex() {
            let digest = executable_digest();
            let lower = hex(&digest);
            let upper = lower.to_ascii_uppercase();
            for raw in [
                lower.clone(),
                upper.clone(),
                format!("  {lower}  "),
                format!("\t{upper}\n"),
            ] {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, &raw);
                let loaded = load(&key).expect("load");
                assert_eq!(loaded.config.sidecar_launch_sha256, Some(digest), "{raw:?}");
            }
        }

        #[test]
        fn launch_sha256_matching_digest_loads_and_stores_the_pin() {
            let digest = executable_digest();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, &hex(&digest));
            let loaded = load(&key).expect("load");
            assert_eq!(loaded.config.sidecar_launch_sha256, Some(digest));
        }

        #[test]
        fn launch_sha256_malformed_is_im001() {
            let valid = hex(&executable_digest());
            let malformed = [
                "abc".to_owned(),
                valid[..63].to_owned(),
                format!("{valid}0"),
                "g".repeat(64),
                format!("{} {}", &valid[..32], &valid[32..]),
                format!("0x{}", &valid[..62]),
                format!("\u{00A0}{valid}\u{00A0}"),
                format!("\u{2003}{valid}"),
            ];
            for raw in malformed {
                let key = launch_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, &raw);
                let error = load(&key).expect_err("malformed pin");
                assert!(
                    matches!(error, ConfigError::InvalidLaunchSha256 { .. }),
                    "{raw:?}: {error}"
                );
                assert_im001(&error);
            }

            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, "abc");
            let error = load(&key).expect_err("malformed pin");
            assert_eq!(
                error.to_string(),
                "invalid SidecarLaunchSha256 'abc': expected 64 hexadecimal characters"
            );
        }

        #[test]
        fn launch_sha256_mismatch_is_invalid_launch_path_im001() {
            let path = executable();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, &"0".repeat(64));
            let error = load(&key).expect_err("mismatched pin");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { value, reason }
                        if value == &path
                            && *reason == "the file's SHA-256 does not match SidecarLaunchSha256"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_sha256_path_checks_precede_pin_parse() {
            let temp = tempfile::tempdir().expect("tempdir");
            let missing = temp.path().join("missing.exe").display().to_string();
            let key = grpc_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_EXECUTABLE, &missing);
            key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, "not-a-digest");
            let error = load(&key).expect_err("missing executable");
            assert!(
                matches!(
                    &error,
                    ConfigError::InvalidLaunchPath { reason, .. }
                        if *reason == "the file does not exist"
                ),
                "{error}"
            );
            assert_im001(&error);
        }

        #[test]
        fn launch_sha256_without_launch_is_inert() {
            let valid = "0".repeat(64);
            for raw in ["abc", valid.as_str()] {
                let key = grpc_key();
                key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, raw);
                let loaded = load(&key).expect("inert pin");
                assert!(loaded.config.sidecar_launch_sha256.is_none(), "{raw:?}");
            }
        }

        #[test]
        fn launch_sha256_pin_only_key_is_not_found_im002() {
            let valid = "0".repeat(64);
            for raw in ["abc", valid.as_str()] {
                let key = TestDriverKey::new();
                key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, raw);
                let error = load(&key).expect_err("pin-only key");
                assert!(
                    matches!(error, ConfigError::NotFound { .. }),
                    "{raw:?}: {error}"
                );
                assert_eq!(error.sql_state(), "IM002");
            }
        }

        #[test]
        fn launch_sha256_non_string_in_launch_mode_is_registry_type_im001() {
            let key = launch_key();
            key.set_u32(REGISTRY_SIDECAR_LAUNCH_SHA256, 7);
            let error = load(&key).expect_err("non-string pin");
            assert!(matches!(error, ConfigError::RegistryType { .. }), "{error}");
            assert_im001(&error);
        }

        #[test]
        fn launch_plan_carries_the_pin_and_for_launch_dial_preserves_it() {
            let digest = executable_digest();
            let key = launch_key();
            key.set(REGISTRY_SIDECAR_LAUNCH_SHA256, &hex(&digest));
            let loaded = load(&key).expect("load");
            let plan = loaded
                .config
                .grpc_client_plan(&loaded.base)
                .expect("launch plan");
            assert_eq!(plan.launch.as_ref().expect("launch").sha256, Some(digest));
            let pin = crate::transport::LaunchPin::new([7_u8; 32]);
            let dial = plan.for_launch_dial(
                4567,
                crate::secret::Secret::new("minted-token".to_owned()),
                pin,
            );
            assert_eq!(
                dial.launch.as_ref().expect("launch").sha256,
                Some(digest),
                "for_launch_dial preserves the executable pin"
            );
        }
    }
}
