//! Reusable conformance harness for flex-odbc sidecar implementations.
//!
//! The harness drives the SDK — either the linked library or a built
//! `flex_odbc.dll` — through the connection lifecycle against a sidecar command
//! line. It is usable as a library by the repository's tests and as the
//! `flex-odbc-test-harness` binary by anyone implementing a sidecar.
//!
//! Test binaries contain many tests, so the process-global environment
//! variables (`FLEX_ODBC_ODBCINST_ROOT`, `MOCK_SIDECAR_*`) can race across
//! tests in the same process unless the suite runs with `--test-threads=1`
//! (see `DEVELOPMENT.md`).

// The wrappers take ODBC handles as raw pointers and assume the caller passes
// handles obtained from this harness; that contract is what keeps the test code
// free of `unsafe` noise.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
// The harness calls the driver's C ABI through raw function pointers; the
// wrappers document the handle contract once at the type level, and adding a
// SAFETY comment to each of the ~350 call sites is deferred.
#![allow(clippy::undocumented_unsafe_blocks)]
// The replay and conformance drivers are long match-heavy dispatchers; the
// host library's ratchet does not apply to the harness.
#![allow(clippy::too_many_lines)]

use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub use flex_odbc_test_support::DllTrustRootsGuard;
use flex_odbc_test_support::{DriverConfigFixture, EnvGuard};
use libloading::Library;

pub mod dm;
pub mod function_baseline_replay;
pub mod function_baselines;
pub mod grpc_conformance;
pub mod parameter_baseline_replay;
pub mod parameter_baselines;
pub mod query_baseline_replay;
pub mod query_baselines;
pub mod setup_sql;

use flex_odbc::odbc::convert::types::{
    CType, SQL_C_BINARY, SQL_C_DEFAULT, SQL_C_GUID, SQL_C_NUMERIC, SQL_C_WCHAR, SQL_VARCHAR,
    SqlType,
};
pub use flex_odbc::odbc::ffi::*;
pub use flex_odbc::odbc::*;
use flex_odbc::platform::{decode_ansi, encode_ansi};

use crate::parameter_baselines::ParameterValue;

pub const SQL_NTS_LEN: SQLSMALLINT = -3;

/// Diagnostic identifier for the record count (`SQLGetDiagField`).
pub const SQL_DIAG_NUMBER: SQLSMALLINT = 2;

/// Diagnostic identifier for the cursor row count (`SQLGetDiagField`).
pub const SQL_DIAG_CURSOR_ROW_COUNT: SQLSMALLINT = -1249;

/// Diagnostic message buffer size. Matches the baseline capture tool so replay
/// observes the same truncation (`SQL_SUCCESS_WITH_INFO`) results.
const DIAG_MESSAGE_LENGTH: usize = 1024;

/// The workspace `target` directory.
pub fn target_dir() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../target"))
}

/// Environment variable holding newline-separated sidecar command lines.
pub const SIDECAR_COMMANDS_ENV: &str = "FLEX_ODBC_CONFORMANCE_SIDECARS";

/// Environment variable naming the directory the samples read source CSVs from.
pub const SAMPLE_DATA_ENV: &str = "FLEX_ODBC_SAMPLE_DATA";

/// Split newline-separated sidecar command lines into individual commands.
///
/// Each line is trimmed, and lines that are empty after trimming are dropped.
pub fn parse_sidecar_commands(value: &str) -> Vec<String> {
    value
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Read the sidecar commands configured for this run.
///
/// `SIDECAR_COMMANDS_ENV` holds newline-separated command lines; an unset
/// variable yields no commands.
pub fn configured_sidecar_commands() -> Vec<String> {
    std::env::var(SIDECAR_COMMANDS_ENV)
        .ok()
        .map(|value| parse_sidecar_commands(&value))
        .unwrap_or_default()
}

/// The default connection string for the lifecycle tier.
pub const DEFAULT_LIFECYCLE_CONNECTION_STRING: &str = "DSN=mock;UID=user;PWD=secret;";
/// The default connection string for the function-baseline replay tier.
pub const DEFAULT_REPLAY_CONNECTION_STRING: &str = "DSN=replay;";
/// The default connection string for the query tier.
pub const DEFAULT_QUERIES_CONNECTION_STRING: &str = "DSN=queries;";
/// The default connection string for the parameter tier.
pub const DEFAULT_PARAMETERS_CONNECTION_STRING: &str = "DSN=parameters;";

const ENV_CONNECTION_STRING: &str = "FLEX_ODBC_HARNESS_CONNECTION_STRING";
const ENV_LIFECYCLE_CONNECTION_STRING: &str = "FLEX_ODBC_HARNESS_LIFECYCLE_CONNECTION_STRING";
const ENV_REPLAY_CONNECTION_STRING: &str = "FLEX_ODBC_HARNESS_REPLAY_CONNECTION_STRING";
const ENV_QUERIES_CONNECTION_STRING: &str = "FLEX_ODBC_HARNESS_QUERIES_CONNECTION_STRING";
const ENV_PARAMETERS_CONNECTION_STRING: &str = "FLEX_ODBC_HARNESS_PARAMETERS_CONNECTION_STRING";

/// The resolved connection string for each tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionStrings {
    pub lifecycle: String,
    pub replay: String,
    pub queries: String,
    pub parameters: String,
}

impl Default for ConnectionStrings {
    fn default() -> Self {
        Self {
            lifecycle: DEFAULT_LIFECYCLE_CONNECTION_STRING.to_owned(),
            replay: DEFAULT_REPLAY_CONNECTION_STRING.to_owned(),
            queries: DEFAULT_QUERIES_CONNECTION_STRING.to_owned(),
            parameters: DEFAULT_PARAMETERS_CONNECTION_STRING.to_owned(),
        }
    }
}

/// Raw connection-string inputs, before precedence and key merging.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionInputs {
    pub base: Option<String>,
    pub lifecycle: Option<String>,
    pub replay: Option<String>,
    pub queries: Option<String>,
    pub parameters: Option<String>,
    pub dsn_keys: Vec<(String, String)>,
    pub user_dsn: Option<String>,
}

/// The per-user DSN a `--user-dsn` run installs before the tiers start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDsnSeed {
    pub name: String,
    pub driver: String,
    pub values: BTreeMap<String, String>,
}

/// The resolved tier connection strings and the optional user DSN seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConnections {
    pub strings: ConnectionStrings,
    pub user_dsn: Option<UserDsnSeed>,
}

/// Parse one `--dsn-key KEY=VALUE` pair without echoing the value.
pub fn parse_dsn_key(text: &str) -> Result<(String, String), String> {
    let Some((key, value)) = text.split_once('=') else {
        return Err("--dsn-key expects KEY=VALUE".to_owned());
    };
    if key.trim().is_empty() {
        return Err("--dsn-key expects a non-empty KEY in KEY=VALUE".to_owned());
    }
    Ok((key.to_owned(), value.to_owned()))
}

/// Environment variable overriding the harness baseline directory.
pub const BASELINE_DIR_ENV: &str = "FLEX_ODBC_HARNESS_BASELINE_DIR";

/// The three baseline file paths a harness run loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselinePaths {
    pub query: PathBuf,
    pub parameter: PathBuf,
    pub function: PathBuf,
}

impl BaselinePaths {
    /// Resolve the baseline files from an override directory, or the checked-in
    /// `data_dir()/expected` directory when none is given.
    pub fn resolve(override_dir: Option<&Path>) -> Self {
        let dir = match override_dir {
            Some(dir) => dir.to_path_buf(),
            None => crate::query_baselines::data_dir().join("expected"),
        };
        Self {
            query: dir.join("query-baselines.json"),
            parameter: dir.join("parameter-baselines.json"),
            function: dir.join("function-baselines.json"),
        }
    }
}

/// Read the baseline directory override from the environment; an empty value
/// counts as unset.
pub fn baseline_dir_from_env() -> Option<PathBuf> {
    std::env::var_os(BASELINE_DIR_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Validate that `dir` exists and is a directory.
///
/// The error names `--baseline-dir` and the offending path.
pub fn validate_baseline_dir(dir: &Path) -> Result<(), String> {
    let metadata = std::fs::metadata(dir)
        .map_err(|error| format!("--baseline-dir {}: {error}", dir.display()))?;
    if !metadata.is_dir() {
        return Err(format!("--baseline-dir {}: not a directory", dir.display()));
    }
    Ok(())
}

/// Parse one `--sidecar-env KEY=VALUE` pair without echoing the value.
///
/// The split is at the first `=`, so the value may be empty or contain `=`.
pub fn parse_sidecar_env(text: &str) -> Result<(String, String), String> {
    let Some((key, value)) = text.split_once('=') else {
        return Err("--sidecar-env expects KEY=VALUE".to_owned());
    };
    if key.is_empty() {
        return Err("--sidecar-env expects a non-empty KEY in KEY=VALUE".to_owned());
    }
    Ok((key.to_owned(), value.to_owned()))
}

/// Read the five connection-string environment variables. An empty value
/// counts as unset.
pub fn connection_inputs_from_env() -> ConnectionInputs {
    fn env_value(name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }
    ConnectionInputs {
        base: env_value(ENV_CONNECTION_STRING),
        lifecycle: env_value(ENV_LIFECYCLE_CONNECTION_STRING),
        replay: env_value(ENV_REPLAY_CONNECTION_STRING),
        queries: env_value(ENV_QUERIES_CONNECTION_STRING),
        parameters: env_value(ENV_PARAMETERS_CONNECTION_STRING),
        ..ConnectionInputs::default()
    }
}

fn apply_dsn_keys(base: Option<&str>, keys: &[(String, String)]) -> Result<Option<String>, String> {
    if keys.is_empty() {
        return Ok(base.map(str::to_owned));
    }
    use flex_odbc::setup_engine::dsn::{ConnectionString, quote_value};
    let mut merged = match base {
        Some(text) => ConnectionString::parse(text)
            .map_err(|_| "the base connection string is not valid".to_owned())?,
        None => ConnectionString::default(),
    };
    for (key, value) in keys {
        let pair = format!("{key}={};", quote_value(value));
        let explicit = ConnectionString::parse(&pair).map_err(|_| {
            "--dsn-key could not be applied to the base connection string".to_owned()
        })?;
        merged = merged.merge(&explicit);
    }
    Ok(Some(merged.to_connection_string()))
}

/// Resolve tier connection strings and the optional user DSN seed.
pub fn resolve_connections(inputs: &ConnectionInputs) -> Result<ResolvedConnections, String> {
    use flex_odbc::setup_engine::dsn::{ConnectionString, validate_dsn_name};
    let base_with_keys = apply_dsn_keys(inputs.base.as_deref(), &inputs.dsn_keys)?;

    let user_dsn = match &inputs.user_dsn {
        Some(name) => {
            validate_dsn_name(name)
                .map_err(|error| format!("--user-dsn is not a valid DSN name: {error}"))?;
            let parsed = match base_with_keys.as_deref() {
                Some(text) => ConnectionString::parse(text)
                    .map_err(|_| "the base connection string is not valid".to_owned())?,
                None => ConnectionString::default(),
            };
            let driver = parsed
                .get("DRIVER")
                .filter(|value| !value.is_empty())
                .unwrap_or("flex-odbc")
                .to_owned();
            let values: BTreeMap<String, String> = parsed
                .iter()
                .filter(|(key, _)| {
                    !key.eq_ignore_ascii_case("DSN") && !key.eq_ignore_ascii_case("DRIVER")
                })
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            Some(UserDsnSeed {
                name: name.clone(),
                driver,
                values,
            })
        }
        None => None,
    };

    let base = match &user_dsn {
        Some(seed) => Some(format!("DSN={};", seed.name)),
        None => base_with_keys,
    };
    let pick = |tier: &Option<String>, default: &str| {
        tier.clone()
            .or_else(|| base.clone())
            .unwrap_or_else(|| default.to_owned())
    };
    let strings = ConnectionStrings {
        lifecycle: pick(&inputs.lifecycle, DEFAULT_LIFECYCLE_CONNECTION_STRING),
        replay: pick(&inputs.replay, DEFAULT_REPLAY_CONNECTION_STRING),
        queries: pick(&inputs.queries, DEFAULT_QUERIES_CONNECTION_STRING),
        parameters: pick(&inputs.parameters, DEFAULT_PARAMETERS_CONNECTION_STRING),
    };
    Ok(ResolvedConnections { strings, user_dsn })
}

/// Whether a sidecar command line names the bundled mock executable.
pub fn is_bundled_mock_sidecar(command: &str) -> bool {
    let trimmed = command.trim_start();
    if trimmed.is_empty() {
        return false;
    }
    let executable = if let Some(rest) = trimmed.strip_prefix('"') {
        match rest.find('"') {
            Some(end) => &rest[..end],
            None => return false,
        }
    } else {
        trimmed
            .split_once(char::is_whitespace)
            .map_or(trimmed, |(first, _)| first)
    };
    let file_name = executable.rsplit(['\\', '/']).next().unwrap_or(executable);
    let stem = if file_name.len() >= 4
        && file_name.as_bytes()[file_name.len() - 4..].eq_ignore_ascii_case(b".exe")
    {
        &file_name[..file_name.len() - 4]
    } else {
        file_name
    };
    stem.eq_ignore_ascii_case("flex-odbc-mock-sidecar")
}

/// A temporary per-user DSN under an isolated HKCU root.
pub struct UserDsnFixture {
    #[cfg(windows)]
    previous: Option<std::ffi::OsString>,
    #[cfg(windows)]
    root: String,
}

impl UserDsnFixture {
    #[cfg(windows)]
    pub fn install(seed: &UserDsnSeed) -> Result<Self, String> {
        use flex_odbc::platform::registry::{self, Root};
        use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\harness-dsn-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let previous = std::env::var_os(ODBCINI_ROOT_ENV);
        // SAFETY: tests that install the fixture run one at a time, and Drop
        // restores the previous value.
        unsafe { std::env::set_var(ODBCINI_ROOT_ENV, &root) };
        if OdbcIni::from_env()
            .write_dsn(Scope::User, &seed.name, &seed.driver, &seed.values)
            .is_err()
        {
            registry::delete(Root::CurrentUser, &root).unwrap_or(());
            // SAFETY: as in the set above.
            unsafe {
                match previous.as_ref() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
            return Err("could not write the test user DSN".to_owned());
        }
        Ok(Self { previous, root })
    }

    #[cfg(not(windows))]
    pub fn install(_seed: &UserDsnSeed) -> Result<Self, String> {
        Err("the user DSN fixture is available on Windows only".to_owned())
    }
}

#[cfg(windows)]
impl Drop for UserDsnFixture {
    fn drop(&mut self) {
        use flex_odbc::platform::registry::{self, Root};
        use flex_odbc::setup_engine::registry::ODBCINI_ROOT_ENV;

        registry::delete(Root::CurrentUser, &self.root).unwrap_or(());
        // SAFETY: the fixture installed the isolated root and preserves the
        // previous value in `previous`.
        unsafe {
            match self.previous.take() {
                Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                None => std::env::remove_var(ODBCINI_ROOT_ENV),
            }
        }
    }
}

#[cfg(not(windows))]
impl Drop for UserDsnFixture {
    fn drop(&mut self) {}
}

/// A temporary driver key plus the mock's report/pid files.
pub struct SidecarConfig {
    env: EnvGuard,
    _temp: tempfile::TempDir,
    _config: DriverConfigFixture,
    // The linked SDK reads the in-process seam; the fixture only injects into a
    // separate DLL. Both guards are held for the fixture's lifetime.
    _roots: Option<flex_odbc::ipc::trust_roots::TrustRootsGuard>,
    connection_string: String,
    pub report: PathBuf,
    pub pidfile: PathBuf,
}

impl SidecarConfig {
    /// The harness mock path, which receives the mock-only
    /// `--exit-on-free-env` flag.
    pub fn new(executable: &Path) -> Self {
        Self::with_config(DriverConfigFixture::with_sidecar(executable))
    }

    /// Use a full gRPC sidecar command line.
    ///
    /// This allows sidecars that are launched through a runtime, such as
    /// `java -jar …` or `dotnet … CSharpSidecar.dll`; the harness appends the
    /// TLS flags. A real sample must not receive the mock-only
    /// `--exit-on-free-env` flag.
    pub fn from_command(command: &str) -> Self {
        Self::with_config(DriverConfigFixture::with_sidecar_command(command))
    }

    // Test fixture setup: a tempdir or trust-root failure means the test
    // environment is broken, so panicking is the intended report.
    #[allow(clippy::expect_used, clippy::panic)]
    fn with_config(config: DriverConfigFixture) -> Self {
        let temp = tempfile::tempdir().expect("tempdir");

        let roots = config.server_certificate().map(|path| {
            let pem = std::fs::read(path)
                .unwrap_or_else(|error| panic!("read the fixture certificate: {error}"));
            flex_odbc::ipc::trust_roots::TrustRootsGuard::install(&pem)
                .unwrap_or_else(|error| panic!("install the test trust roots: {error}"))
        });

        let report = temp.path().join("report.txt");
        let pidfile = temp.path().join("pid.txt");

        // Spawned sidecars inherit these variables. The mock ignores the
        // report/pid variables if it does not write them.
        let env = EnvGuard::new();
        env.set("MOCK_SIDECAR_REPORT", &report);
        env.set("MOCK_SIDECAR_PIDFILE", &pidfile);
        env.set(SAMPLE_DATA_ENV, query_baselines::data_dir());
        env.remove("MOCK_SIDECAR_MODE");
        env.remove("MOCK_SIDECAR_SQLSTATE");
        env.remove("MOCK_SIDECAR_MESSAGE");
        for name in [
            "MOCK_SIDECAR_AUTH_METHODS",
            "MOCK_SIDECAR_AUTH_REQUIRED",
            "MOCK_SIDECAR_AUTH_OAUTH2_ISSUER",
            "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
            "MOCK_SIDECAR_AUTH_OAUTH2_SCOPE",
            "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
            "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL",
            "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_TOKEN_TYPE",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRES_IN",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_SCOPE",
            "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRY_MODE",
            "MOCK_SIDECAR_AUTH_OAUTH2_FLOW",
            "MOCK_SIDECAR_AUTH_OAUTH2_FLOWS",
            "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH",
            "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI",
            "MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS",
            "MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS",
            "MOCK_SIDECAR_AUTH_REJECT_FAMILY",
            "MOCK_SIDECAR_AUTH_REJECT_COUNT",
            "MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE",
            "MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT",
            "MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME",
            "MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL",
            "MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT",
            "MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL",
            "MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME",
            "MOCK_SIDECAR_WITHHOLD_CANCEL",
            "MOCK_SIDECAR_ASYNC_RELEASE",
            "MOCK_SIDECAR_ASYNC_DELAY_MS",
            "MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS",
            "MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY",
            "MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT",
            "MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS",
            "MOCK_SIDECAR_GET_INFO_VALUES",
            "MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES",
            "MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED",
            "MOCK_SIDECAR_TYPE_INFO",
            "MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE",
            "MOCK_SIDECAR_TXN_CAPABLE",
            "MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE",
            "MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE",
            "MOCK_SIDECAR_TXN_CAPABLE_MALFORMED",
            "MOCK_SIDECAR_TRANSACTIONS",
            "MOCK_SIDECAR_END_TRAN_NO_DATA",
            "MOCK_SIDECAR_END_TRAN_UNEXPECTED",
            "MOCK_SIDECAR_WITHHOLD_USER_NAME",
            "MOCK_SIDECAR_USER_NAME",
            "MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE",
            "MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE",
            "MOCK_SIDECAR_USER_NAME_MALFORMED",
            "MOCK_SIDECAR_CALL_TIMEOUT_MS",
            "MOCK_SIDECAR_BULK_FAIL_ROW",
            "MOCK_SIDECAR_BULK_FAIL_SQLSTATE",
            "MOCK_SIDECAR_BULK_WARN_ROW",
            "MOCK_SIDECAR_BULK_WARN_SQLSTATE",
            "MOCK_SIDECAR_BULK_WHOLE_FAIL",
            "MOCK_SIDECAR_BULK_NO_SET_POS",
            "MOCK_SIDECAR_SET_POS_REFRESH_FAIL",
            "MOCK_SIDECAR_BROWSE_CONNECT",
            "MOCK_SIDECAR_BROWSE_WARN",
            "MOCK_SIDECAR_BROWSE_SURROGATE",
        ] {
            env.remove(name);
        }

        Self {
            env,
            _temp: temp,
            _config: config,
            _roots: roots,
            connection_string: DEFAULT_LIFECYCLE_CONNECTION_STRING.to_owned(),
            report,
            pidfile,
        }
    }

    /// Set the lifecycle connection string the shared lifecycle body uses.
    pub fn set_connection_string(&mut self, value: &str) {
        self.connection_string = value.to_owned();
    }

    /// The fixture's temporary directory, for setup schemas and material.
    pub fn dir(&self) -> &Path {
        self._config.dir()
    }

    /// Set `SetupSchema` and `SetupProvider` on the driver key.
    pub fn set_setup(&self, schema: Option<&Path>, provider: Option<&str>) {
        if let Some(schema) = schema {
            self._config
                .set("SetupSchema", &schema.display().to_string());
        }
        if let Some(provider) = provider {
            self._config.set("SetupProvider", provider);
        }
    }

    /// Set one process-global mock variable for the sidecar this fixture spawns.
    pub fn set_env(&self, name: &'static str, value: &str) {
        self.env.set(name, value);
    }

    /// Advertise unimplemented ODBC functions on the mock's hello reply.
    pub fn set_unimplemented_functions(&self, functions: &[&str]) {
        if functions.is_empty() {
            self.env.remove("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS");
        } else {
            self.env
                .set("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", functions.join(","));
        }
    }

    pub fn set_mode(&self, mode: &str) {
        self.env.set("MOCK_SIDECAR_MODE", mode);
    }

    pub fn clear_mode(&self) {
        self.env.remove("MOCK_SIDECAR_MODE");
    }

    /// Set a driver-key value (for example `SqlDialect`) on the fixture key.
    pub fn set_driver_value(&self, name: &str, value: &str) {
        self._config.set(name, value);
    }

    // Test helper: a missing or malformed pid file is a test failure, so
    // panicking is the intended report.
    #[allow(clippy::expect_used)]
    pub fn read_pid(&self) -> u32 {
        std::fs::read_to_string(&self.pidfile)
            .expect("sidecar pid file")
            .trim()
            .parse()
            .expect("pid")
    }

    pub fn reported(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }

    /// The bounded stderr tail captured from every sidecar child this fixture
    /// spawned. The tail includes a child's `grpc listening on` line, so a
    /// test can prove the capture is live before asserting an absence.
    pub fn stderr_tail(&self) -> String {
        self._config.stderr_tail().unwrap_or_default()
    }

    /// The server certificate path for the fixture's in-process forwarder.
    ///
    /// The linked SDK trusts it through the guard this fixture installs; a
    /// separate DLL needs it injected through [`DllTrustRootsGuard`].
    pub fn server_certificate(&self) -> Option<&Path> {
        self._config.server_certificate()
    }
}

/// How much of the mock's behavior a scenario can observe.
#[derive(Clone, Copy)]
pub struct Expectations {
    pub report: bool,
    pub pidfile: bool,
    /// Whether mock-shaped assertions (exact echo, report line, non-ASCII DSN,
    /// truncation, SQLDescribeParam shape, SQLConnect success) apply.
    pub mock: bool,
}

/// The configuration facts the shared lifecycle body may inspect.
///
/// The fixture supplies its own environment guard, so the lifecycle body is
/// transport-agnostic.
pub trait LifecycleConfig {
    /// The connection string the lifecycle body connects with.
    fn connection_string(&self) -> &str {
        DEFAULT_LIFECYCLE_CONNECTION_STRING
    }

    /// The spawned sidecar's pid. Called only when
    /// [`Expectations::pidfile`] is set.
    fn read_pid(&self) -> u32;

    /// The mock's report file. Called only when [`Expectations::report`] is
    /// set.
    fn reported(&self) -> String;
}

impl LifecycleConfig for SidecarConfig {
    fn connection_string(&self) -> &str {
        &self.connection_string
    }

    fn read_pid(&self) -> u32 {
        SidecarConfig::read_pid(self)
    }

    fn reported(&self) -> String {
        SidecarConfig::reported(self)
    }
}

/// How a `SQLTables` filter argument is shaped: a null pointer, a
/// NUL-terminated buffer (`SQL_NTS`), or an explicit byte length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    Null,
    Nts,
    Explicit,
}

/// One `SQLTables` filter argument.
///
/// The text is owned so the caller can build all four filters before the call.
/// A NULL filter is the application's null pointer (unconstrained); an empty
/// `text` with [`FilterKind::Explicit`] is a valid zero-length filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterArg {
    pub kind: FilterKind,
    pub text: Vec<u8>,
    pub length: SQLSMALLINT,
}

impl FilterArg {
    pub fn null() -> Self {
        Self {
            kind: FilterKind::Null,
            text: Vec::new(),
            length: 0,
        }
    }

    pub fn nts(text: &[u8]) -> Self {
        let mut text = text.to_vec();
        text.push(0);
        Self {
            kind: FilterKind::Nts,
            text,
            length: SQL_NTS_LEN,
        }
    }

    pub fn explicit(text: &[u8], length: SQLSMALLINT) -> Self {
        debug_assert!(
            length < 0 || usize::try_from(length).unwrap_or(usize::MAX) <= text.len(),
            "explicit filter length {length} exceeds the {} byte text",
            text.len()
        );
        Self {
            kind: FilterKind::Explicit,
            text: text.to_vec(),
            length,
        }
    }

    fn pointer_length(&mut self) -> (*mut SQLCHAR, SQLSMALLINT) {
        match self.kind {
            FilterKind::Null => (std::ptr::null_mut(), 0),
            FilterKind::Nts => (self.text.as_mut_ptr(), SQL_NTS_LEN),
            FilterKind::Explicit => (self.text.as_mut_ptr(), self.length),
        }
    }
}

/// The buffers a bound fetch wrote for one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundValue {
    pub column: SQLUSMALLINT,
    pub target_type: SQLSMALLINT,
    /// The indicator the driver wrote, or `None` when the application passed
    /// a null indicator pointer.
    pub indicator: Option<SQLLEN>,
    /// The data buffer after the fetch (the C type's size for fixed targets,
    /// `BufferLength` bytes for character targets).
    pub bytes: Vec<u8>,
}

/// The bookmark cell an application points `SQL_ATTR_FETCH_BOOKMARK_PTR` at.
/// The variable-length bookmark is driver-defined, so the replay feeds back the
/// value the driver itself wrote instead of an asserted literal.
#[derive(Debug, Clone, Copy)]
pub enum FetchBookmarkSource {
    /// The retained data buffer bound to this column (column 0 after a fetch).
    Column(SQLUSMALLINT),
    /// A little-endian 8-byte cell holding this value. A fixed-length bookmark
    /// reads its low 4 bytes.
    Value(u64),
}

/// One bound column's retained application buffers.
struct BoundColumn {
    target_type: SQLSMALLINT,
    data: Vec<u8>,
    /// The application's logical buffer size (the C type's size for a fixed
    /// target or `BufferLength` for a character target).
    size: usize,
    /// The indicator cell, padded so a positive `SQL_ATTR_ROW_BIND_OFFSET_PTR`
    /// shift stays in bounds.
    indicator: Option<Vec<u8>>,
}

/// Per-driver application buffers retained by [`DriverApi::bind_col`] so
/// [`DriverApi::fetch_bound`] can report what the driver wrote. The driver
/// stores the raw addresses, so the buffers must outlive the binding.
#[derive(Default)]
struct BoundBuffers {
    columns: Mutex<HashMap<(usize, SQLUSMALLINT), BoundColumn>>,
    /// The row-wise bind offset cell per statement, when the application set
    /// `SQL_ATTR_ROW_BIND_OFFSET_PTR`.
    offsets: Mutex<HashMap<usize, Box<isize>>>,
    /// The bookmark cell per statement, when the application points
    /// `SQL_ATTR_FETCH_BOOKMARK_PTR` at an explicit value.
    fetch_bookmarks: Mutex<HashMap<usize, Box<[u8; 8]>>>,
}

/// Bytes of headroom added to every retained data buffer so a positive
/// `SQL_ATTR_ROW_BIND_OFFSET_PTR` shift stays in bounds.
const BIND_OFFSET_HEADROOM: usize = 64;

/// Rows a retained binding buffer must accommodate: the host writes one
/// element per rowset element, and a replay scenario's rowset size is at most
/// this. Row-wise binding multiplies this by the bind type.
const BOUND_ARRAY_ROWS: usize = 16;

impl BoundBuffers {
    fn lock(&self) -> MutexGuard<'_, HashMap<(usize, SQLUSMALLINT), BoundColumn>> {
        self.columns
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn remove(&self, stmt: SQLHSTMT, column: SQLUSMALLINT) {
        self.lock().remove(&(stmt as usize, column));
    }

    /// Drop every retained buffer for a statement after the host has released
    /// its bindings (`SQL_UNBIND`, `SQL_DROP`, or the handle free).
    fn remove_statement(&self, stmt: SQLHSTMT) {
        self.lock()
            .retain(|(handle, _), _| *handle != stmt as usize);
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(stmt as usize));
        self.fetch_bookmarks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(stmt as usize));
    }

    /// Store the row-wise bind offset cell and return its address for the
    /// driver's `SQL_ATTR_ROW_BIND_OFFSET_PTR`.
    fn set_bind_offset(&self, stmt: SQLHSTMT, offset: isize) -> *mut SQLLEN {
        let mut cell = Box::new(offset as SQLLEN);
        let pointer = &mut *cell as *mut SQLLEN;
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, cell);
        pointer
    }

    fn bind_offset(&self, stmt: SQLHSTMT) -> isize {
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|cell| **cell)
            .unwrap_or(0)
    }

    /// Resolve a `SQL_ATTR_FETCH_BOOKMARK_PTR` source to a retained cell. A
    /// column source points at that column's bound data buffer, which the
    /// driver itself filled with the bookmark; the value source stores an
    /// explicit little-endian 8-byte cell.
    fn fetch_bookmark_pointer(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> *mut std::ffi::c_void {
        match source {
            FetchBookmarkSource::Column(column) => {
                let mut columns = self.lock();
                columns
                    .get_mut(&(stmt as usize, column))
                    .map(|entry| entry.data.as_mut_ptr().cast())
                    .unwrap_or(std::ptr::null_mut())
            }
            FetchBookmarkSource::Value(value) => {
                let mut cell = Box::new(value.to_le_bytes());
                let pointer = cell.as_mut_ptr().cast();
                self.fetch_bookmarks
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(stmt as usize, cell);
                pointer
            }
        }
    }

    fn store(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        data: Vec<u8>,
        size: usize,
        indicator: Option<Vec<u8>>,
    ) {
        self.lock().insert(
            (stmt as usize, column),
            BoundColumn {
                target_type,
                data,
                size,
                indicator,
            },
        );
    }

    /// The bound columns of a statement in ascending column order, applying
    /// the current row-wise bind offset.
    fn snapshot(&self, stmt: SQLHSTMT) -> Vec<BoundValue> {
        let offset = self.bind_offset(stmt);
        let shift = usize::try_from(offset).unwrap_or(0);
        let columns = self.lock();
        let mut values: Vec<BoundValue> = columns
            .iter()
            .filter(|((handle, _), _)| *handle == stmt as usize)
            .map(|((_, column), entry)| {
                let start = shift.min(entry.data.len());
                let end = start.saturating_add(entry.size).min(entry.data.len());
                let indicator = entry.indicator.as_ref().map(|bytes| {
                    let mut cell = [0_u8; std::mem::size_of::<SQLLEN>()];
                    if let Some(slice) = bytes.get(shift..shift + cell.len()) {
                        cell.copy_from_slice(slice);
                    }
                    SQLLEN::from_le_bytes(cell)
                });
                BoundValue {
                    column: *column,
                    target_type: entry.target_type,
                    indicator,
                    bytes: entry.data[start..end].to_vec(),
                }
            })
            .collect();
        values.sort_by_key(|value| value.column);
        values
    }
}

/// One parameter's retained data buffer and indicator cell.
type RetainedParameter = (Vec<u8>, Option<Box<SQLLEN>>);

/// Per-driver parameter buffers retained by [`DriverApi::bind_parameter`] so the
/// APD/IPD pointer fields stay non-null for the whole binding. The driver stores
/// the raw addresses, so the buffers must outlive the binding.
#[derive(Default)]
struct ParamBuffers {
    parameters: Mutex<HashMap<(usize, SQLUSMALLINT), RetainedParameter>>,
}

impl ParamBuffers {
    fn lock(&self) -> MutexGuard<'_, HashMap<(usize, SQLUSMALLINT), RetainedParameter>> {
        self.parameters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn store(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        data: Vec<u8>,
        indicator: Option<Box<SQLLEN>>,
    ) {
        self.lock()
            .insert((stmt as usize, parameter), (data, indicator));
    }

    /// The retained value buffer and indicator of a bound parameter, as the
    /// driver left them after the last execute. `None` when the parameter was
    /// not bound with a value buffer, or when its indicator pointer was null.
    fn read(&self, stmt: SQLHSTMT, parameter: SQLUSMALLINT) -> Option<(Vec<u8>, SQLLEN)> {
        let guard = self.lock();
        let (data, indicator) = guard.get(&(stmt as usize, parameter))?;
        let indicator = indicator.as_ref().map(|value| **value)?;
        Some((data.clone(), indicator))
    }
}

/// Bind one parameter through a driver call, retaining the buffers on success.
///
/// `buffer_length` overrides the value buffer's length (for example a negative
/// authored length); `indicator` is `None` for a null `StrLen_or_IndPtr` or the
/// seeded indicator cell for a real buffer.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindParameter`, and `stmt` a live statement
/// handle. The returned buffers are handed to that driver only.
#[allow(clippy::too_many_arguments)]
unsafe fn bind_parameter_retained(
    buffers: &ParamBuffers,
    bind: impl FnOnce(*mut std::ffi::c_void, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    parameter: SQLUSMALLINT,
    value_type: SQLSMALLINT,
    value: ParameterValuePointer,
    buffer_length: Option<SQLLEN>,
    indicator: Option<SQLLEN>,
) -> SQLRETURN {
    let mut data = if value == ParameterValuePointer::Buffer {
        // Fixed targets use their C size; character and other variable targets
        // get a representative buffer. The value is not read by these captures.
        let length = buffer_length
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or_else(|| {
                CType::try_from(value_type)
                    .ok()
                    .and_then(CType::size)
                    .unwrap_or(256)
            });
        vec![0u8; length]
    } else {
        Vec::new()
    };
    let data_ptr = match value {
        ParameterValuePointer::Buffer => data.as_mut_ptr().cast(),
        ParameterValuePointer::Null => std::ptr::null_mut(),
        ParameterValuePointer::Token(token) => token as *mut std::ffi::c_void,
    };
    let passed_length = buffer_length.unwrap_or(data.len() as SQLLEN);
    let mut indicator_value: Option<Box<SQLLEN>> = indicator.map(Box::new);
    let indicator_ptr = indicator_value
        .as_mut()
        .map_or(std::ptr::null_mut(), |value| &mut **value as *mut SQLLEN);
    let return_code = bind(data_ptr, passed_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, parameter, data, indicator_value);
    }
    return_code
}

/// Encode a fixture value for `SQLBindParameter`.
///
/// Character values are the active-code-page bytes plus a NUL for `SQL_C_CHAR`
/// and UTF-16LE plus a NUL for `SQL_C_WCHAR`; the returned indicator is the byte
/// length without the terminator, and `BufferLength` is `data.len()`. A fixed C
/// value is its little-endian representation with the C type's size as the
/// indicator.
// A fixture value whose C type does not match the binding is a test-authoring
// error, so panicking with the mismatch is the intended report.
#[allow(clippy::panic)]
fn parameter_value_bytes(
    value: &ParameterValue,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
) -> (Vec<u8>, SQLLEN) {
    // `SQL_C_DEFAULT` resolves to the bound SQL type's default C type before
    // classification (D8), so the mock seeds the buffer as that C type.
    let value_type = if value_type == SQL_C_DEFAULT {
        SqlType::try_from(parameter_type)
            .map(|sql_type| sql_type.default_c_type() as SQLSMALLINT)
            .unwrap_or(value_type)
    } else {
        value_type
    };
    // `SQL_C_BINARY` and the output-only fixed targets (`SQL_C_NUMERIC`,
    // `SQL_C_GUID`) carry a typed fixture value that is not the C buffer's
    // shape; the mock only needs a correctly sized buffer for the bind.
    if value_type == SQL_C_BINARY {
        return match value {
            ParameterValue::Text(text) => {
                let data = encode_ansi(text);
                let indicator = data.len() as SQLLEN;
                (data, indicator)
            }
            ParameterValue::Integer(number) => (number.to_le_bytes().to_vec(), 4),
            ParameterValue::Float(number) => (number.to_le_bytes().to_vec(), 4),
            ParameterValue::Double(number) => (number.to_le_bytes().to_vec(), 8),
            ParameterValue::Date(date) => (date.to_bytes(), 6),
            ParameterValue::Time(time) => (time.to_bytes(), 6),
            ParameterValue::Timestamp(timestamp) => (timestamp.to_bytes(), 16),
        };
    }
    if matches!(value_type, SQL_C_NUMERIC | SQL_C_GUID) {
        let size = CType::try_from(value_type)
            .ok()
            .and_then(CType::size)
            .unwrap_or(0);
        return (vec![0u8; size], size as SQLLEN);
    }
    if !value.matches_type(value_type) {
        panic!(
            "SQLBindParameter value {value:?} does not match C type {value_type} \
             (expected SQL_C_CHAR, SQL_C_WCHAR, SQL_C_SLONG, SQL_C_FLOAT, \
             SQL_C_DOUBLE, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, or \
             SQL_C_TYPE_TIMESTAMP)"
        );
    }
    match value {
        ParameterValue::Text(text) => {
            let mut data = if value_type == SQL_C_WCHAR {
                text.encode_utf16()
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect()
            } else {
                encode_ansi(text)
            };
            let indicator = data.len() as SQLLEN;
            data.push(0);
            if value_type == SQL_C_WCHAR {
                data.push(0);
            }
            (data, indicator)
        }
        ParameterValue::Integer(number) => (number.to_le_bytes().to_vec(), 4),
        ParameterValue::Float(number) => (number.to_le_bytes().to_vec(), 4),
        ParameterValue::Double(number) => (number.to_le_bytes().to_vec(), 8),
        ParameterValue::Date(date) => (date.to_bytes(), 6),
        ParameterValue::Time(time) => (time.to_bytes(), 6),
        ParameterValue::Timestamp(timestamp) => (timestamp.to_bytes(), 16),
    }
}

/// Bind one parameter with its actual value bytes, retaining the buffers on
/// success.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindParameter`, and `stmt` a live statement
/// handle. The retained buffers are handed to that driver only.
unsafe fn bind_parameter_value_retained(
    buffers: &ParamBuffers,
    bind: impl FnOnce(*mut std::ffi::c_void, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    parameter: SQLUSMALLINT,
    mut data: Vec<u8>,
    indicator: SQLLEN,
) -> SQLRETURN {
    let buffer_length = data.len() as SQLLEN;
    let data_ptr = data.as_mut_ptr().cast();
    let mut indicator_value = Box::new(indicator);
    let indicator_ptr = &mut *indicator_value as *mut SQLLEN;
    let return_code = bind(data_ptr, buffer_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, parameter, data, Some(indicator_value));
    }
    return_code
}

/// The data buffer for a C target: the C type's size for fixed targets and
/// `BufferLength` bytes for character and deferred targets, plus headroom for a
/// positive row-wise bind offset.
fn bound_buffer(target_type: SQLSMALLINT, buffer_length: SQLLEN) -> Vec<u8> {
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    // Leave room for a row-wise bind type as well as column-wise array
    // elements: the host writes one element per rowset row.
    vec![0u8; size.max(64) * BOUND_ARRAY_ROWS + BIND_OFFSET_HEADROOM]
}

/// Bind one column through a driver call, retaining the buffers on success.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindCol`, and `stmt` a live statement
/// handle. The returned buffers are handed to that driver only.
#[allow(clippy::too_many_arguments)]
unsafe fn bind_retained(
    buffers: &BoundBuffers,
    bind: impl FnOnce(SQLPOINTER, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
    target: bool,
    indicator: bool,
) -> SQLRETURN {
    if !target {
        let return_code = bind(std::ptr::null_mut(), buffer_length, std::ptr::null_mut());
        if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            buffers.remove(stmt, column);
        }
        return return_code;
    }

    let mut data = bound_buffer(target_type, buffer_length);
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    let mut indicator_value = indicator.then(|| {
        vec![0u8; std::mem::size_of::<SQLLEN>() * BOUND_ARRAY_ROWS + BIND_OFFSET_HEADROOM]
    });
    let indicator_ptr = indicator_value
        .as_mut()
        .map_or(std::ptr::null_mut(), |value| value.as_mut_ptr().cast());
    let return_code = bind(data.as_mut_ptr().cast(), buffer_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, column, target_type, data, size, indicator_value);
    }
    return_code
}

/// Whether a return code carries a successful result (with or without info).
fn success(return_code: SQLRETURN) -> bool {
    return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO
}

/// Snapshot bound buffers after a fetch.
fn fetch_bound_values(
    buffers: &BoundBuffers,
    return_code: SQLRETURN,
    stmt: SQLHSTMT,
) -> (SQLRETURN, Vec<BoundValue>) {
    let values = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.snapshot(stmt)
    } else {
        Vec::new()
    };
    (return_code, values)
}

/// Per-driver rowset output buffers retained by
/// [`DriverApi::set_stmt_attr_row_status_ptr`] and
/// [`DriverApi::set_stmt_attr_rows_fetched_ptr`] so a fetch can report what the
/// driver wrote.
#[derive(Default)]
struct RowsetBuffers {
    row_status: Mutex<HashMap<usize, Vec<SQLUSMALLINT>>>,
    rows_fetched: Mutex<HashMap<usize, Box<SQLULEN>>>,
}

/// The largest status array a replay scenario needs; the driver writes one
/// entry per rowset element.
const ROW_STATUS_CAPACITY: usize = 1024;

impl RowsetBuffers {
    fn set_row_status(&self, stmt: SQLHSTMT) -> *mut SQLUSMALLINT {
        let mut statuses = vec![0u16; ROW_STATUS_CAPACITY];
        let pointer = statuses.as_mut_ptr();
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, statuses);
        pointer
    }

    fn set_rows_fetched(&self, stmt: SQLHSTMT) -> *mut SQLULEN {
        let mut cell = Box::new(0usize);
        let pointer = &mut *cell as *mut SQLULEN;
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, cell);
        pointer
    }

    fn fetched(&self, stmt: SQLHSTMT) -> Option<SQLULEN> {
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|cell| **cell)
    }

    fn statuses(&self, stmt: SQLHSTMT, rowset_size: usize) -> Vec<SQLUSMALLINT> {
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|statuses| statuses[..rowset_size.min(statuses.len())].to_vec())
            .unwrap_or_default()
    }

    fn remove_statement(&self, stmt: SQLHSTMT) {
        let key = &(stmt as usize);
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(key);
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(key);
    }
}

/// The rowset size the host currently has for a statement.
fn current_rowset_size(stmt: SQLHSTMT) -> usize {
    let (return_code, value) = get_stmt_attr_handle(stmt, SQL_ATTR_ROW_ARRAY_SIZE);
    if success(return_code) && value as usize > 0 {
        value as usize
    } else {
        1
    }
}

/// The outputs of one `SQLExtendedFetch` call.
///
/// The statement-level fields report what the driver wrote to
/// `SQL_ATTR_ROWS_FETCHED_PTR`/`SQL_ATTR_ROW_STATUS_PTR`, which the 2.x
/// entrypoint must leave untouched while it fills the call's own buffers.
#[derive(Debug, Default)]
pub struct ExtendedFetchOutcome {
    pub return_code: SQLRETURN,
    pub bindings: Vec<BoundValue>,
    pub row_count: SQLULEN,
    pub row_status: Vec<SQLUSMALLINT>,
    pub stmt_rows_fetched: Option<SQLULEN>,
    pub stmt_row_status: Vec<SQLUSMALLINT>,
}

/// The `SQLBindParameter` `ParameterValuePtr` an application passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterValuePointer {
    /// A scratch buffer the driver may read for an ordinary input value.
    Buffer,
    /// A null `ParameterValuePtr` (a NULL or data-at-execution parameter).
    Null,
    /// An opaque application token passed as the pointer value, returned by
    /// `SQLParamData` while its data is being supplied.
    Token(usize),
}

///
/// Method names follow the ODBC entrypoint minus the `SQL` prefix. Helpers that
/// are not entrypoints are named for what they do.
pub trait DriverApi {
    /// `SQLAllocHandle` (ODBC 3.0).
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE);

    /// `SQLAllocEnv` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_ENV)`.
    fn alloc_env(&self) -> (SQLRETURN, SQLHENV) {
        let (return_code, env) = self.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
        (return_code, env)
    }

    /// `SQLAllocConnect` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_DBC)`.
    fn alloc_connect(&self, env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
        let (return_code, dbc) = self.alloc_handle(SQL_HANDLE_DBC, env);
        (return_code, dbc)
    }

    /// `SQLAllocStmt` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_STMT)`.
    fn alloc_stmt(&self, dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT) {
        let (return_code, stmt) = self.alloc_handle(SQL_HANDLE_STMT, dbc);
        (return_code, stmt)
    }

    /// `SQLSetEnvAttr`.
    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN;

    /// `SQLSetConnectAttr`: `value` is the raw `ValuePtr`, forwarded as the
    /// pointer value itself (never dereferenced), and `string_length` is the
    /// application's `SQLINTEGER`.
    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetStmtAttr`: `value` is the raw `ValuePtr`, forwarded as the
    /// pointer value itself (never dereferenced), and `string_length` is the
    /// application's `SQLINTEGER`.
    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLDriverConnect`.
    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLConnect`. `user` and `auth` are null when not supplied.
    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN;

    /// `SQLDisconnect`.
    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN;

    /// `SQLPrepare`. `text` is null when the caller supplies a null
    /// `StatementText` pointer.
    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN;

    /// `SQLDescribeParam`: the return code, data type, column size, decimal
    /// digits, and nullability. Outputs are zero when the call fails.
    #[allow(clippy::type_complexity)]
    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT);

    /// `SQLNumParams`: the return code and the reported parameter count.
    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLExecDirect`. `text` is null when the caller supplies a null
    /// `StatementText` pointer.
    fn exec_direct(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER)
    -> SQLRETURN;

    /// `SQLExecute`: execute the query stored by `SQLPrepare`.
    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLMoreResults`: advance to the next result set or row count of a
    /// batch.
    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLParamData`: the return code and the `ValuePtrPtr` token (zero when
    /// the call does not report a data-at-execution parameter).
    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize);

    /// `SQLPutData`: one chunk, or a null `DataPtr` for `SQL_NULL_DATA`.
    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN;

    /// `SQLFetch`.
    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLBindCol`. `target`/`indicator` false pass a null pointer (a null
    /// target unbinds). On success the harness retains the data and indicator
    /// buffers so [`Self::fetch_bound`] can report what the driver wrote.
    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN;

    /// `SQLFetch` followed by the bound buffers in column order. Buffers are
    /// reported only for `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`.
    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>);

    /// `SQLFetchScroll` followed by the bound buffer, the rows-fetched count,
    /// and the row status array. The outputs are `None`/empty when the
    /// application did not set the corresponding attribute. Buffers are
    /// reported only for `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`.
    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> (
        SQLRETURN,
        Vec<BoundValue>,
        Option<SQLULEN>,
        Vec<SQLUSMALLINT>,
    );

    /// `SQLExtendedFetch` followed by its own row-count and row-status buffers
    /// plus the statement-level rowset buffers, which the 2.x entrypoint does
    /// not write.
    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome;

    /// `SQLSetStmtAttr(SQL_ATTR_ROW_STATUS_PTR)` with a retained status array.
    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_ROWS_FETCHED_PTR)` with a retained counter.
    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_ROW_BIND_OFFSET_PTR)` with a retained offset
    /// cell initialized to `offset`.
    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_FETCH_BOOKMARK_PTR)` with a retained bookmark
    /// cell. A column source feeds back the driver-written bookmark; a value
    /// source stores an explicit bookmark. Both are driver-defined values.
    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN;

    /// `SQLBindParameter`. `value`/`indicator` false pass a null pointer. On
    /// success the harness retains the buffers so the APD pointer fields stay
    /// non-null while the binding is in effect.
    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        value: ParameterValuePointer,
        buffer_length: Option<SQLLEN>,
        indicator: Option<SQLLEN>,
    ) -> SQLRETURN;

    /// `SQLBindParameter` with a fixture's typed value: builds the C buffer from
    /// the value (active-code-page or UTF-16LE text plus a NUL), sets the
    /// indicator to the byte length without the terminator, and binds
    /// `binding.input_output_type`. On success the harness retains the buffers
    /// so the APD pointer fields stay non-null while the binding is in effect.
    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN;

    /// The value buffer and indicator a bound input/output or output parameter
    /// holds after the last execute. `None` without a retained buffer.
    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)>;

    /// `SQLGetStmtAttr` with a `SQLHDESC` output buffer: the return code and the
    /// descriptor token (null on failure).
    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC);

    /// `SQLSetStmtAttr` with a descriptor (or null) `ValuePtr`.
    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN;

    /// `SQLGetDescField` for a numeric field, read into a zeroed pointer-sized
    /// buffer so a narrower documented width still reads correctly.
    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLGetDescField` for a pointer field: whether the returned pointer is
    /// non-null.
    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool);

    /// `SQLGetDescField` for a character field: the decoded ANSI text (`None`
    /// for a null buffer) and the untruncated `StringLengthPtr`.
    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLGetDescFieldW` for a numeric field, read at its documented width.
    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLGetDescFieldW` for a pointer field: whether it is set.
    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool);

    /// `SQLGetDescFieldW` for a character field: the decoded UTF-16LE text
    /// (`None` for a null buffer) and the untruncated byte `StringLengthPtr`.
    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLGetDescRec`: the seven record fields. `None` passes a null output
    /// pointer; the caller reads the values it supplied.
    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u8]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN;

    /// `SQLGetDescRecW`: the seven record fields with a UTF-16LE name whose
    /// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` units. `None` passes a
    /// null output pointer; the caller reads the values it supplied.
    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u16]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN;
    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN;

    /// `SQLSetDescField` for an integer field: `value` travels in `ValuePtr`
    /// itself and `buffer_length` is the recorded `BufferLength`.
    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescField` for a pointer field; `None` passes a null `ValuePtr`.
    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLSetDescField` for an ANSI character field. `text` includes its NUL
    /// terminator; `buffer_length` is the recorded byte count.
    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for an integer field: `value` travels in `ValuePtr`
    /// itself and `buffer_length` is the recorded `BufferLength`.
    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for a pointer field; `None` passes a null `ValuePtr`.
    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for a character field. `text` includes its NUL unit;
    /// `buffer_length` is the recorded UTF-16LE byte count.
    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescRec`: write one descriptor record's fields. `None` passes a
    /// null pointer for each of the three deferred pointer arguments.
    #[allow(clippy::too_many_arguments)]
    fn set_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<SQLPOINTER>,
        string_length_ptr: Option<SQLPOINTER>,
        indicator_ptr: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLCopyDesc`: copy every field from `source` to `target` except
    /// `SQL_DESC_ALLOC_TYPE`.
    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN;

    /// `SQLNumResultCols`: the return code and the reported column count.
    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLNumResultCols` with a null `ColumnCountPtr`: the return code.
    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLDescribeCol`: the return code plus the name (`None` when the name
    /// buffer is null), untruncated name length, concise type, column size,
    /// decimal digits, and nullability.
    #[allow(clippy::type_complexity)]
    fn describe_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (
        SQLRETURN,
        Option<String>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    );

    /// `SQLColAttribute` for a numeric field: the return code and the value.
    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLColAttribute` for a character field: the return code, the decoded
    /// text (`None` for a null `CharacterAttributePtr`), and the untruncated
    /// `StringLengthPtr`.
    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLColAttributeW` for a character field: the return code, the decoded
    /// UTF-16LE text (`None` for a null `CharacterAttributePtr`), and the
    /// untruncated byte `StringLengthPtr`.
    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLRowCount`: the return code and the cached row count.
    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN);

    /// `SQLGetTypeInfo`: the return code. The catalog result set is read with
    /// the existing metadata and fetch methods.
    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN;

    /// `SQLTables`: the return code. Each filter carries its null/NTS/explicit
    /// shape, and the catalog result set is read with the existing metadata and
    /// fetch methods.
    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        table_type: FilterArg,
    ) -> SQLRETURN;

    /// `SQLColumns`: the return code. Each filter carries its null/NTS/explicit
    /// shape, and the catalog result set is read with the existing metadata and
    /// fetch methods.
    fn columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLPrimaryKeys`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. The catalog result set is
    /// read with the existing metadata and fetch methods.
    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLForeignKeys`: the return code. All six filters carry their
    /// null/NTS/explicit shape (a null table selects a mode, but both table
    /// names may not be null). The catalog result set is read with the existing
    /// metadata and fetch methods.
    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &self,
        stmt: SQLHSTMT,
        pk_catalog: FilterArg,
        pk_schema: FilterArg,
        pk_table: FilterArg,
        fk_catalog: FilterArg,
        fk_schema: FilterArg,
        fk_table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLStatistics`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. `unique` and `reserved` are
    /// the `SQL_INDEX_*` and `SQL_QUICK`/`SQL_ENSURE` values. The catalog
    /// result set is read with the existing metadata and fetch methods.
    fn statistics(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN;

    /// `SQLSpecialColumns`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. `identifier_type` is
    /// `SQL_BEST_ROWID`/`SQL_ROWVER`; `scope` and `nullable` are forwarded
    /// verbatim. The catalog result set is read with the existing metadata and
    /// fetch methods.
    #[allow(clippy::too_many_arguments)]
    fn special_columns(
        &self,
        stmt: SQLHSTMT,
        identifier_type: SQLSMALLINT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLProcedures`: the return code. All three filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/procedure names are search patterns
    /// the backend interprets. The catalog result set is read with the existing
    /// metadata and fetch methods.
    fn procedures(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
    ) -> SQLRETURN;

    /// `SQLProcedureColumns`: the return code. All four filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/procedure/column names are search
    /// patterns the backend interprets. The catalog result set is read with the
    /// existing metadata and fetch methods.
    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLTablePrivileges`: the return code. All three filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/table names are search patterns the
    /// backend interprets. The catalog result set is read with the existing
    /// metadata and fetch methods.
    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLColumnPrivileges`: the return code. All four filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained for catalog,
    /// schema, and column; the required table carries its text). The catalog,
    /// schema, and table names are literal values and the column name is a
    /// search pattern the backend interprets. The catalog result set is read
    /// with the existing metadata and fetch methods.
    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLGetInfo`: the return code, the output buffer (read as the
    /// InfoType's C width), and `StringLengthPtr`. `null_value` passes a null
    /// `InfoValuePtr`.
    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT);

    /// `SQLGetFunctions`: the return code and the raw output buffer.
    ///
    /// The buffer is one element for an individual id,
    /// `SQL_API_ALL_FUNCTIONS_SIZE` for `SQL_API_ALL_FUNCTIONS`, and
    /// `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` for `SQL_API_ODBC3_ALL_FUNCTIONS`.
    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>);

    /// `SQLGetData` for ANSI character data. Returns the return code, the
    /// decoded text (`None` for `SQL_NULL_DATA`), and the indicator.
    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>);

    /// `SQLGetData` returning the raw target bytes.
    ///
    /// Character targets (`SQL_C_CHAR`/`SQL_C_WCHAR`) allocate at least
    /// `buffer_length` bytes (one byte when it is 0, so the target stays
    /// non-null); fixed targets allocate the C type's size and pass the
    /// recorded `buffer_length` through (the driver ignores it).
    /// `null_indicator` passes
    /// a null `StrLen_or_IndPtr`, matching a capture that records
    /// `nullIndicator: true`.
    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>);

    /// `SQLFreeStmt`.
    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN;

    /// `SQLCloseCursor`.
    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetCursorName`. `name` is the `CursorName` buffer (`None` for a
    /// null pointer) and `name_length` is the recorded `NameLength`
    /// (`SQL_NTS` when the capture used a NUL-terminated buffer).
    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLSetCursorNameW`. `name` is the UTF-16LE `CursorName` buffer (`None`
    /// for a null pointer) and `name_length` is the recorded `NameLength` in
    /// `SQLWCHAR` units (`SQL_NTS` when the capture used a NUL-terminated
    /// buffer).
    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLGetCursorName`: the return code, the decoded name (`None` for a null
    /// `CursorName`), and the untruncated `NameLengthPtr` character count.
    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLGetCursorNameW`: the return code, the decoded name (`None` for a
    /// null `CursorName`), and the untruncated `NameLengthPtr` in SQLWCHAR
    /// units.
    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLNativeSql`: the return code, the ANSI text that fits in the output
    /// buffer (`None` for a null `OutStatementText`), and the untruncated
    /// `TextLength2Ptr`. `text` is null when the caller supplies a null
    /// `InStatementText` pointer.
    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLNativeSqlW`: the return code, the decoded text that fits in the
    /// output buffer (`None` for a null `OutStatementText`), and the
    /// untruncated `TextLength2Ptr` in SQLWCHAR units. `text` is a slice of
    /// UTF-16LE code units; `text_length` and `buffer_length` are unit counts
    /// passed unchanged.
    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLFreeHandle`.
    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;

    /// `SQLCancelHandle`.
    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;

    /// `SQLCancel`: the statement form of `SQLCancelHandle`.
    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN;

    /// `SQLCompleteAsync`: poll an asynchronous operation. A null
    /// `async_ret_code` passes a null `AsyncRetCodePtr`.
    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN;

    /// The first diagnostic record as `SQLSTATE: message`.
    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String;

    /// `SQLGetDiagRec`: the return code and, when the record exists, its
    /// SQLSTATE without the message.
    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>);

    /// `SQLGetDiagField` for `SQL_DIAG_NUMBER`.
    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32);

    /// `SQLGetDiagField` for `SQL_DIAG_CURSOR_ROW_COUNT`.
    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN);
}

/// Uses the linked SDK library.
#[derive(Default)]
pub struct LibraryDriver {
    bound: BoundBuffers,
    parameters: ParamBuffers,
    rowset: RowsetBuffers,
}

impl DriverApi for LibraryDriver {
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
        alloc_handle(handle_type, input)
    }

    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        set_env_attr(env, attribute, value)
    }

    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_connect_attr(dbc, attribute, value, string_length)
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_stmt_attr(stmt, attribute, value, string_length)
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        driver_connect(dbc, input, out)
    }

    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN {
        connect(dbc, server, user, auth)
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        disconnect(dbc)
    }

    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
        prepare(stmt, text, length)
    }

    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
        describe_param(stmt, parameter_number)
    }

    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        num_params(stmt)
    }

    fn exec_direct(
        &self,
        stmt: SQLHSTMT,
        text: Option<&mut [u8]>,
        length: SQLINTEGER,
    ) -> SQLRETURN {
        exec_direct(stmt, text, length)
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        execute(stmt)
    }

    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN {
        more_results(stmt)
    }

    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize) {
        param_data(stmt)
    }

    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
        put_data(stmt, data, length)
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        fetch(stmt)
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN {
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_retained(
                &self.bound,
                |target_value, buffer_length, indicator_ptr| {
                    SQLBindCol(
                        stmt,
                        column,
                        target_type,
                        target_value,
                        buffer_length,
                        indicator_ptr,
                    )
                },
                stmt,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            )
        }
    }

    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>) {
        fetch_bound_values(&self.bound, fetch(stmt), stmt)
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> (
        SQLRETURN,
        Vec<BoundValue>,
        Option<SQLULEN>,
        Vec<SQLUSMALLINT>,
    ) {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = current_rowset_size(stmt);
        let return_code = fetch_scroll(stmt, fetch_orientation, fetch_offset);
        let bindings = if success(return_code) {
            self.bound.snapshot(stmt)
        } else {
            Vec::new()
        };
        (
            return_code,
            bindings,
            self.rowset.fetched(stmt),
            self.rowset.statuses(stmt, rowset_size),
        )
    }

    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = current_rowset_size(stmt);
        extended_fetch_outcome(
            stmt,
            rowset_size,
            fetch_orientation,
            fetch_offset,
            |orientation, offset, row_count, row_status| {
                // SAFETY: the statement is live and both output buffers are
                // sized for the current rowset.
                unsafe { SQLExtendedFetch(stmt, orientation, offset, row_count, row_status) }
            },
            &self.bound,
            &self.rowset,
        )
    }

    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_row_status(stmt).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, pointer)
    }

    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_rows_fetched(stmt).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, pointer)
    }

    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN {
        let pointer = self.bound.set_bind_offset(stmt, offset).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, pointer)
    }

    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN {
        let pointer = self.bound.fetch_bookmark_pointer(stmt, source);
        set_stmt_attr_pointer(stmt, SQL_ATTR_FETCH_BOOKMARK_PTR, pointer)
    }

    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        value: ParameterValuePointer,
        buffer_length: Option<SQLLEN>,
        indicator: Option<SQLLEN>,
    ) -> SQLRETURN {
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind_parameter(
                        stmt,
                        parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                value_type,
                value,
                buffer_length,
                indicator,
            )
        }
    }

    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN {
        let (data, indicator) =
            parameter_value_bytes(&binding.value, binding.value_type, binding.parameter_type);
        let parameter = binding.number;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_value_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind_parameter(
                        stmt,
                        parameter,
                        binding.input_output_type,
                        binding.value_type,
                        binding.parameter_type,
                        binding.column_size,
                        binding.decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                data,
                indicator,
            )
        }
    }

    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)> {
        self.parameters.read(stmt, parameter)
    }

    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
        get_stmt_attr_handle(stmt, attribute)
    }

    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN {
        set_stmt_attr_handle(stmt, attribute, value)
    }

    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        get_desc_field_numeric(desc, rec, field)
    }

    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        get_desc_field_pointer(desc, rec, field)
    }

    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        get_desc_field_character(desc, rec, field, buffer_length)
    }

    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        get_desc_field_numeric_w(desc, rec, field)
    }

    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        get_desc_field_pointer_w(desc, rec, field)
    }

    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        get_desc_field_character_w(desc, rec, field, buffer_length, null_buffer)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u8]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        get_desc_rec(
            desc,
            rec,
            name,
            buffer_length,
            string_length,
            type_,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
        exec_direct_w(stmt, text, length)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u16]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        get_desc_rec_w(
            desc,
            rec,
            name,
            buffer_length,
            string_length,
            type_,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }

    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_numeric(desc, rec, field, value, buffer_length)
    }

    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        set_desc_field_pointer(desc, rec, field, value)
    }

    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_character(desc, rec, field, text, buffer_length)
    }

    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_numeric_w(desc, rec, field, value, buffer_length)
    }

    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        set_desc_field_pointer_w(desc, rec, field, value)
    }

    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_character_w(desc, rec, field, text, buffer_length)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<SQLPOINTER>,
        string_length_ptr: Option<SQLPOINTER>,
        indicator_ptr: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        set_desc_rec(
            desc,
            rec,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data_ptr,
            string_length_ptr,
            indicator_ptr,
        )
    }

    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
        copy_desc(source, target)
    }

    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        num_result_cols(stmt)
    }

    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN {
        num_result_cols_null_output(stmt)
    }

    fn describe_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (
        SQLRETURN,
        Option<String>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    ) {
        describe_col(stmt, column, buffer_length, null_name)
    }

    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        col_attribute_numeric(stmt, column, field)
    }

    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        col_attribute_character(stmt, column, field, buffer_length, null_buffer)
    }

    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        col_attribute_character_w(stmt, column, field, buffer_length, null_buffer)
    }

    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
        row_count(stmt)
    }

    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
        get_type_info(stmt, data_type)
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        table_type: FilterArg,
    ) -> SQLRETURN {
        tables(stmt, catalog, schema, table, table_type)
    }

    fn columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        columns(stmt, catalog, schema, table, column)
    }

    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN {
        primary_keys(stmt, catalog, schema, table)
    }

    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &self,
        stmt: SQLHSTMT,
        pk_catalog: FilterArg,
        pk_schema: FilterArg,
        pk_table: FilterArg,
        fk_catalog: FilterArg,
        fk_schema: FilterArg,
        fk_table: FilterArg,
    ) -> SQLRETURN {
        foreign_keys(
            stmt, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
        )
    }

    fn statistics(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN {
        statistics(stmt, catalog, schema, table, unique, reserved)
    }

    #[allow(clippy::too_many_arguments)]
    fn special_columns(
        &self,
        stmt: SQLHSTMT,
        identifier_type: SQLSMALLINT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> SQLRETURN {
        special_columns(
            stmt,
            identifier_type,
            catalog,
            schema,
            table,
            scope,
            nullable,
        )
    }

    fn procedures(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
    ) -> SQLRETURN {
        procedures(stmt, catalog, schema, proc)
    }

    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        procedure_columns(stmt, catalog, schema, proc, column)
    }

    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN {
        table_privileges(stmt, catalog, schema, table)
    }

    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        column_privileges(stmt, catalog, schema, table, column)
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        get_info(dbc, info_type, buffer_length, null_value)
    }

    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
        get_functions(dbc, function_id)
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
        get_data(stmt, column, target_type, buffer_length)
    }

    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>) {
        let mut buffer = target_buffer(target_type, buffer_length);
        let pointer = if buffer.is_empty() {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut indicator: SQLLEN = 0;
        let indicator_ptr: *mut SQLLEN = if null_indicator {
            std::ptr::null_mut()
        } else {
            &mut indicator
        };
        // SAFETY: the statement handle is live, the target buffer is writable
        // for the C target's size, and a non-null indicator pointer is valid.
        let return_code = unsafe {
            SQLGetData(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                indicator_ptr,
            )
        };
        (return_code, indicator, buffer)
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        let return_code = free_stmt(stmt, option);
        if success(return_code) && (option == SQL_UNBIND || option == SQL_DROP) {
            self.bound.remove_statement(stmt);
            self.rowset.remove_statement(stmt);
        }
        return_code
    }

    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN {
        close_cursor(stmt)
    }

    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        set_cursor_name(stmt, name, name_length)
    }

    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        set_cursor_name_w(stmt, name, name_length)
    }

    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name(stmt, buffer_length, null_name)
    }

    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_w(stmt, buffer_length, null_name)
    }

    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql(dbc, text, text_length, buffer_length, null_output)
    }

    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_w(dbc, text, text_length, buffer_length, null_output)
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        let return_code = free_handle(handle_type, handle);
        if handle_type == SQL_HANDLE_STMT && success(return_code) {
            self.bound.remove_statement(handle);
            self.rowset.remove_statement(handle);
        }
        return_code
    }

    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        cancel_handle(handle_type, handle)
    }

    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN {
        cancel(statement)
    }

    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN {
        complete_async(handle_type, handle, async_ret_code)
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        diagnostics(handle_type, handle)
    }

    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        get_diag_rec(handle_type, handle, record)
    }

    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        get_diag_field(handle_type, handle)
    }

    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN) {
        get_diag_cursor_row_count(handle_type, handle)
    }
}

type AllocHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type CancelHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type CancelFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
type CompleteAsyncFn =
    unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLRETURN) -> SQLRETURN;
type SetEnvAttrFn =
    unsafe extern "system" fn(SQLHENV, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type SetConnectAttrFn =
    unsafe extern "system" fn(SQLHDBC, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type DriverConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLHWND,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type SqlConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type DisconnectFn = unsafe extern "system" fn(SQLHDBC) -> SQLRETURN;
type ExecDirectFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLINTEGER) -> SQLRETURN;
type ExecDirectWFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLINTEGER) -> SQLRETURN;
type ExecuteFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type MoreResultsFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type ParamDataFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLPOINTER) -> SQLRETURN;
type PutDataFn = unsafe extern "system" fn(SQLHSTMT, SQLPOINTER, SQLLEN) -> SQLRETURN;
type FetchFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type FetchScrollFn = unsafe extern "system" fn(SQLHSTMT, SQLSMALLINT, SQLLEN) -> SQLRETURN;
type ExtendedFetchFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLLEN,
    *mut SQLULEN,
    *mut SQLUSMALLINT,
) -> SQLRETURN;
type BindColFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type NumResultColsFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLSMALLINT) -> SQLRETURN;
type NumParamsFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLSMALLINT) -> SQLRETURN;
type DescribeColFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLULEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type ColAttributeFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLUSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
) -> SQLRETURN;
type RowCountFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLLEN) -> SQLRETURN;
type GetTypeInfoFn = unsafe extern "system" fn(SQLHSTMT, SQLSMALLINT) -> SQLRETURN;
type TablesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type PrimaryKeysFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type StatisticsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    SQLUSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type SpecialColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
) -> SQLRETURN;
type ProceduresFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type TablePrivilegesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ColumnPrivilegesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ProcedureColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ForeignKeysFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type GetInfoFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLUSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetFunctionsFn =
    unsafe extern "system" fn(SQLHDBC, SQLUSMALLINT, *mut SQLUSMALLINT) -> SQLRETURN;
type DescribeParamFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLULEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDataFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type FreeStmtFn = unsafe extern "system" fn(SQLHSTMT, SQLUSMALLINT) -> SQLRETURN;
type CloseCursorFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type SetCursorNameFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLSMALLINT) -> SQLRETURN;
type SetCursorNameWFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLSMALLINT) -> SQLRETURN;
type GetCursorNameFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN;
type GetCursorNameWFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN;
type NativeSqlFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLCHAR,
    SQLINTEGER,
    *mut SQLCHAR,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type NativeSqlWFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLWCHAR,
    SQLINTEGER,
    *mut SQLWCHAR,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type BindParameterFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLULEN,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type StmtAttrFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLINTEGER,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescFieldFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescFieldWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescRecFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDescRecWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    *mut SQLWCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type SetDescFieldFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
) -> SQLRETURN;
type SetDescFieldWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
) -> SQLRETURN;
type SetDescRecFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLLEN,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    *mut SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type CopyDescFn = unsafe extern "system" fn(SQLHDESC, SQLHDESC) -> SQLRETURN;
type GetDiagFieldFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDiagRecFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    *mut SQLCHAR,
    *mut SQLINTEGER,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;

/// Uses the built `flex_odbc.dll`, loaded at runtime.
pub struct DllDriver {
    path: PathBuf,
    _library: Library,
    alloc: AllocHandleFn,
    free: FreeHandleFn,
    cancel_handle: CancelHandleFn,
    cancel: CancelFn,
    complete_async: CompleteAsyncFn,
    set_env_attr: SetEnvAttrFn,
    set_connect_attr: SetConnectAttrFn,
    driver_connect: DriverConnectFn,
    connect: SqlConnectFn,
    disconnect: DisconnectFn,
    prepare: ExecDirectFn,
    describe_param: DescribeParamFn,
    num_params: NumParamsFn,
    exec_direct: ExecDirectFn,
    exec_direct_w: ExecDirectWFn,
    execute: ExecuteFn,
    more_results: MoreResultsFn,
    param_data: ParamDataFn,
    put_data: PutDataFn,
    fetch: FetchFn,
    fetch_scroll: FetchScrollFn,
    extended_fetch: ExtendedFetchFn,
    bind_col: BindColFn,
    bind_parameter: BindParameterFn,
    bound: BoundBuffers,
    parameters: ParamBuffers,
    rowset: RowsetBuffers,
    get_stmt_attr: StmtAttrFn,
    set_stmt_attr: StmtAttrFn,
    get_desc_field: GetDescFieldFn,
    get_desc_field_w: GetDescFieldWFn,
    get_desc_rec: GetDescRecFn,
    get_desc_rec_w: GetDescRecWFn,
    set_desc_field: SetDescFieldFn,
    set_desc_field_w: SetDescFieldWFn,
    set_desc_rec: SetDescRecFn,
    copy_desc: CopyDescFn,
    num_result_cols: NumResultColsFn,
    describe_col: DescribeColFn,
    col_attribute: ColAttributeFn,
    col_attribute_w: ColAttributeFn,
    row_count: RowCountFn,
    get_type_info: GetTypeInfoFn,
    tables: TablesFn,
    columns: ColumnsFn,
    primary_keys: PrimaryKeysFn,
    foreign_keys: ForeignKeysFn,
    statistics: StatisticsFn,
    special_columns: SpecialColumnsFn,
    procedures: ProceduresFn,
    table_privileges: TablePrivilegesFn,
    column_privileges: ColumnPrivilegesFn,
    procedure_columns: ProcedureColumnsFn,
    get_info: GetInfoFn,
    get_functions: GetFunctionsFn,
    get_data: GetDataFn,
    free_stmt: FreeStmtFn,
    close_cursor: CloseCursorFn,
    set_cursor_name: SetCursorNameFn,
    set_cursor_name_w: SetCursorNameWFn,
    get_cursor_name: GetCursorNameFn,
    get_cursor_name_w: GetCursorNameWFn,
    native_sql: NativeSqlFn,
    native_sql_w: NativeSqlWFn,
    get_diag_rec: GetDiagRecFn,
    get_diag_field: GetDiagFieldFn,
}

impl DllDriver {
    pub fn load(path: &Path) -> Result<Self, String> {
        // SAFETY: loading the driver DLL is inherently unsafe; the symbols are
        // resolved with the signatures the driver exports.
        let library = unsafe { Library::new(path) }
            .map_err(|error| format!("could not load {}: {error}", path.display()))?;

        let alloc = *unsafe { library.get::<AllocHandleFn>(b"SQLAllocHandle\0") }
            .map_err(|error| format!("missing SQLAllocHandle: {error}"))?;
        let free = *unsafe { library.get::<FreeHandleFn>(b"SQLFreeHandle\0") }
            .map_err(|error| format!("missing SQLFreeHandle: {error}"))?;
        let cancel_handle = *unsafe { library.get::<CancelHandleFn>(b"SQLCancelHandle\0") }
            .map_err(|error| format!("missing SQLCancelHandle: {error}"))?;
        let cancel = *unsafe { library.get::<CancelFn>(b"SQLCancel\0") }
            .map_err(|error| format!("missing SQLCancel: {error}"))?;
        let complete_async = *unsafe { library.get::<CompleteAsyncFn>(b"SQLCompleteAsync\0") }
            .map_err(|error| format!("missing SQLCompleteAsync: {error}"))?;
        let set_env_attr = *unsafe { library.get::<SetEnvAttrFn>(b"SQLSetEnvAttr\0") }
            .map_err(|error| format!("missing SQLSetEnvAttr: {error}"))?;
        let set_connect_attr = *unsafe { library.get::<SetConnectAttrFn>(b"SQLSetConnectAttr\0") }
            .map_err(|error| format!("missing SQLSetConnectAttr: {error}"))?;
        let driver_connect = *unsafe { library.get::<DriverConnectFn>(b"SQLDriverConnect\0") }
            .map_err(|error| format!("missing SQLDriverConnect: {error}"))?;
        let connect = *unsafe { library.get::<SqlConnectFn>(b"SQLConnect\0") }
            .map_err(|error| format!("missing SQLConnect: {error}"))?;
        let disconnect = *unsafe { library.get::<DisconnectFn>(b"SQLDisconnect\0") }
            .map_err(|error| format!("missing SQLDisconnect: {error}"))?;
        let prepare = *unsafe { library.get::<ExecDirectFn>(b"SQLPrepare\0") }
            .map_err(|error| format!("missing SQLPrepare: {error}"))?;
        let describe_param = *unsafe { library.get::<DescribeParamFn>(b"SQLDescribeParam\0") }
            .map_err(|error| format!("missing SQLDescribeParam: {error}"))?;
        let num_params = *unsafe { library.get::<NumParamsFn>(b"SQLNumParams\0") }
            .map_err(|error| format!("missing SQLNumParams: {error}"))?;
        let exec_direct = *unsafe { library.get::<ExecDirectFn>(b"SQLExecDirect\0") }
            .map_err(|error| format!("missing SQLExecDirect: {error}"))?;
        let exec_direct_w = *unsafe { library.get::<ExecDirectWFn>(b"SQLExecDirectW\0") }
            .map_err(|error| format!("missing SQLExecDirectW: {error}"))?;
        let execute = *unsafe { library.get::<ExecuteFn>(b"SQLExecute\0") }
            .map_err(|error| format!("missing SQLExecute: {error}"))?;
        let more_results = *unsafe { library.get::<MoreResultsFn>(b"SQLMoreResults\0") }
            .map_err(|error| format!("missing SQLMoreResults: {error}"))?;
        let param_data = *unsafe { library.get::<ParamDataFn>(b"SQLParamData\0") }
            .map_err(|error| format!("missing SQLParamData: {error}"))?;
        let put_data = *unsafe { library.get::<PutDataFn>(b"SQLPutData\0") }
            .map_err(|error| format!("missing SQLPutData: {error}"))?;
        let fetch = *unsafe { library.get::<FetchFn>(b"SQLFetch\0") }
            .map_err(|error| format!("missing SQLFetch: {error}"))?;
        let fetch_scroll = *unsafe { library.get::<FetchScrollFn>(b"SQLFetchScroll\0") }
            .map_err(|error| format!("missing SQLFetchScroll: {error}"))?;
        let extended_fetch = *unsafe { library.get::<ExtendedFetchFn>(b"SQLExtendedFetch\0") }
            .map_err(|error| format!("missing SQLExtendedFetch: {error}"))?;
        let bind_col = *unsafe { library.get::<BindColFn>(b"SQLBindCol\0") }
            .map_err(|error| format!("missing SQLBindCol: {error}"))?;
        let bind_parameter = *unsafe { library.get::<BindParameterFn>(b"SQLBindParameter\0") }
            .map_err(|error| format!("missing SQLBindParameter: {error}"))?;
        let get_stmt_attr = *unsafe { library.get::<StmtAttrFn>(b"SQLGetStmtAttr\0") }
            .map_err(|error| format!("missing SQLGetStmtAttr: {error}"))?;
        let set_stmt_attr = *unsafe { library.get::<StmtAttrFn>(b"SQLSetStmtAttr\0") }
            .map_err(|error| format!("missing SQLSetStmtAttr: {error}"))?;
        let get_desc_field = *unsafe { library.get::<GetDescFieldFn>(b"SQLGetDescField\0") }
            .map_err(|error| format!("missing SQLGetDescField: {error}"))?;
        let get_desc_field_w = *unsafe { library.get::<GetDescFieldWFn>(b"SQLGetDescFieldW\0") }
            .map_err(|error| format!("missing SQLGetDescFieldW: {error}"))?;
        let get_desc_rec = *unsafe { library.get::<GetDescRecFn>(b"SQLGetDescRec\0") }
            .map_err(|error| format!("missing SQLGetDescRec: {error}"))?;
        let get_desc_rec_w = *unsafe { library.get::<GetDescRecWFn>(b"SQLGetDescRecW\0") }
            .map_err(|error| format!("missing SQLGetDescRecW: {error}"))?;
        let set_desc_field = *unsafe { library.get::<SetDescFieldFn>(b"SQLSetDescField\0") }
            .map_err(|error| format!("missing SQLSetDescField: {error}"))?;
        let set_desc_field_w = *unsafe { library.get::<SetDescFieldWFn>(b"SQLSetDescFieldW\0") }
            .map_err(|error| format!("missing SQLSetDescFieldW: {error}"))?;
        let set_desc_rec = *unsafe { library.get::<SetDescRecFn>(b"SQLSetDescRec\0") }
            .map_err(|error| format!("missing SQLSetDescRec: {error}"))?;
        let copy_desc = *unsafe { library.get::<CopyDescFn>(b"SQLCopyDesc\0") }
            .map_err(|error| format!("missing SQLCopyDesc: {error}"))?;
        let num_result_cols = *unsafe { library.get::<NumResultColsFn>(b"SQLNumResultCols\0") }
            .map_err(|error| format!("missing SQLNumResultCols: {error}"))?;
        let describe_col = *unsafe { library.get::<DescribeColFn>(b"SQLDescribeCol\0") }
            .map_err(|error| format!("missing SQLDescribeCol: {error}"))?;
        let col_attribute = *unsafe { library.get::<ColAttributeFn>(b"SQLColAttribute\0") }
            .map_err(|error| format!("missing SQLColAttribute: {error}"))?;
        let col_attribute_w = *unsafe { library.get::<ColAttributeFn>(b"SQLColAttributeW\0") }
            .map_err(|error| format!("missing SQLColAttributeW: {error}"))?;
        let row_count = *unsafe { library.get::<RowCountFn>(b"SQLRowCount\0") }
            .map_err(|error| format!("missing SQLRowCount: {error}"))?;
        let get_type_info = *unsafe { library.get::<GetTypeInfoFn>(b"SQLGetTypeInfo\0") }
            .map_err(|error| format!("missing SQLGetTypeInfo: {error}"))?;
        let tables = *unsafe { library.get::<TablesFn>(b"SQLTables\0") }
            .map_err(|error| format!("missing SQLTables: {error}"))?;
        let columns = *unsafe { library.get::<ColumnsFn>(b"SQLColumns\0") }
            .map_err(|error| format!("missing SQLColumns: {error}"))?;
        let primary_keys = *unsafe { library.get::<PrimaryKeysFn>(b"SQLPrimaryKeys\0") }
            .map_err(|error| format!("missing SQLPrimaryKeys: {error}"))?;
        let foreign_keys = *unsafe { library.get::<ForeignKeysFn>(b"SQLForeignKeys\0") }
            .map_err(|error| format!("missing SQLForeignKeys: {error}"))?;
        let statistics = *unsafe { library.get::<StatisticsFn>(b"SQLStatistics\0") }
            .map_err(|error| format!("missing SQLStatistics: {error}"))?;
        let special_columns = *unsafe { library.get::<SpecialColumnsFn>(b"SQLSpecialColumns\0") }
            .map_err(|error| format!("missing SQLSpecialColumns: {error}"))?;
        let procedures = *unsafe { library.get::<ProceduresFn>(b"SQLProcedures\0") }
            .map_err(|error| format!("missing SQLProcedures: {error}"))?;
        let table_privileges =
            *unsafe { library.get::<TablePrivilegesFn>(b"SQLTablePrivileges\0") }
                .map_err(|error| format!("missing SQLTablePrivileges: {error}"))?;
        let column_privileges =
            *unsafe { library.get::<ColumnPrivilegesFn>(b"SQLColumnPrivileges\0") }
                .map_err(|error| format!("missing SQLColumnPrivileges: {error}"))?;
        let procedure_columns =
            *unsafe { library.get::<ProcedureColumnsFn>(b"SQLProcedureColumns\0") }
                .map_err(|error| format!("missing SQLProcedureColumns: {error}"))?;
        let get_info = *unsafe { library.get::<GetInfoFn>(b"SQLGetInfo\0") }
            .map_err(|error| format!("missing SQLGetInfo: {error}"))?;
        let get_functions = *unsafe { library.get::<GetFunctionsFn>(b"SQLGetFunctions\0") }
            .map_err(|error| format!("missing SQLGetFunctions: {error}"))?;
        let get_data = *unsafe { library.get::<GetDataFn>(b"SQLGetData\0") }
            .map_err(|error| format!("missing SQLGetData: {error}"))?;
        let free_stmt = *unsafe { library.get::<FreeStmtFn>(b"SQLFreeStmt\0") }
            .map_err(|error| format!("missing SQLFreeStmt: {error}"))?;
        let close_cursor = *unsafe { library.get::<CloseCursorFn>(b"SQLCloseCursor\0") }
            .map_err(|error| format!("missing SQLCloseCursor: {error}"))?;
        let set_cursor_name = *unsafe { library.get::<SetCursorNameFn>(b"SQLSetCursorName\0") }
            .map_err(|error| format!("missing SQLSetCursorName: {error}"))?;
        let set_cursor_name_w = *unsafe { library.get::<SetCursorNameWFn>(b"SQLSetCursorNameW\0") }
            .map_err(|error| format!("missing SQLSetCursorNameW: {error}"))?;
        let get_cursor_name = *unsafe { library.get::<GetCursorNameFn>(b"SQLGetCursorName\0") }
            .map_err(|error| format!("missing SQLGetCursorName: {error}"))?;
        let get_cursor_name_w = *unsafe { library.get::<GetCursorNameWFn>(b"SQLGetCursorNameW\0") }
            .map_err(|error| format!("missing SQLGetCursorNameW: {error}"))?;
        let native_sql = *unsafe { library.get::<NativeSqlFn>(b"SQLNativeSql\0") }
            .map_err(|error| format!("missing SQLNativeSql: {error}"))?;
        let native_sql_w = *unsafe { library.get::<NativeSqlWFn>(b"SQLNativeSqlW\0") }
            .map_err(|error| format!("missing SQLNativeSqlW: {error}"))?;
        let get_diag_rec = *unsafe { library.get::<GetDiagRecFn>(b"SQLGetDiagRec\0") }
            .map_err(|error| format!("missing SQLGetDiagRec: {error}"))?;
        let get_diag_field = *unsafe { library.get::<GetDiagFieldFn>(b"SQLGetDiagField\0") }
            .map_err(|error| format!("missing SQLGetDiagField: {error}"))?;

        Ok(Self {
            path: path.to_path_buf(),
            _library: library,
            alloc,
            free,
            cancel_handle,
            cancel,
            complete_async,
            set_env_attr,
            set_connect_attr,
            driver_connect,
            connect,
            disconnect,
            prepare,
            describe_param,
            num_params,
            exec_direct,
            exec_direct_w,
            execute,
            more_results,
            param_data,
            put_data,
            fetch,
            fetch_scroll,
            extended_fetch,
            bind_col,
            bind_parameter,
            bound: BoundBuffers::default(),
            parameters: ParamBuffers::default(),
            rowset: RowsetBuffers::default(),
            get_stmt_attr,
            set_stmt_attr,
            get_desc_field,
            get_desc_field_w,
            get_desc_rec,
            get_desc_rec_w,
            set_desc_field,
            set_desc_field_w,
            set_desc_rec,
            copy_desc,
            num_result_cols,
            describe_col,
            col_attribute,
            col_attribute_w,
            row_count,
            get_type_info,
            tables,
            columns,
            primary_keys,
            foreign_keys,
            statistics,
            special_columns,
            procedures,
            table_privileges,
            column_privileges,
            procedure_columns,
            get_info,
            get_functions,
            get_data,
            free_stmt,
            close_cursor,
            set_cursor_name,
            set_cursor_name_w,
            get_cursor_name,
            get_cursor_name_w,
            native_sql,
            native_sql_w,
            get_diag_rec,
            get_diag_field,
        })
    }

    /// The path this driver loaded.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Inject the test-only trust roots into the DLL this driver loaded.
    ///
    /// The path is passed explicitly, so the guard targets the same module this
    /// driver drives rather than a discovery through `FLEX_ODBC_DLL`.
    pub fn install_trust_roots(&self, pem: &[u8]) -> Result<DllTrustRootsGuard, String> {
        DllTrustRootsGuard::install_for(&self.path, pem)
    }

    /// The ARD row array size read through the loaded DLL.
    fn rowset_size(&self, stmt: SQLHSTMT) -> usize {
        let mut rowset_size: SQLULEN = 0;
        // SAFETY: the statement handle is live and the output buffer is valid.
        let attr_return = unsafe {
            (self.get_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                (&mut rowset_size as *mut SQLULEN).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        if success(attr_return) && rowset_size as usize > 0 {
            rowset_size as usize
        } else {
            1
        }
    }
}

impl DriverApi for DllDriver {
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
        let mut output: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: the input handle is valid for the handle type and the output
        // pointer is valid.
        let return_code = unsafe { (self.alloc)(handle_type, input, &mut output) };
        (return_code, output)
    }

    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is the integer value itself.
        unsafe { (self.set_env_attr)(env, attribute, value as SQLPOINTER, 0) }
    }

    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is forwarded as captured.
        unsafe { (self.set_connect_attr)(dbc, attribute, value, string_length) }
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the statement handle is live and ValuePtr is forwarded as
        // captured; the trailing pointer is the harness's shared five-argument
        // StmtAttrFn convention, not an SQLSetStmtAttr length argument.
        unsafe { (self.set_stmt_attr)(stmt, attribute, value, string_length, std::ptr::null_mut()) }
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        let mut out_len: SQLSMALLINT = 0;
        // SAFETY: input is NUL-terminated and out is writable for its length.
        let return_code = unsafe {
            (self.driver_connect)(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                SQL_NTS_LEN,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut out_len,
                SQL_DRIVER_NOPROMPT,
            )
        };
        (return_code, out_len)
    }

    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN {
        let (user_ptr, user_len) = connect_argument(user);
        let (auth_ptr, auth_len) = connect_argument(auth);
        // SAFETY: the server buffer is NUL-terminated; user and auth are either
        // NUL-terminated or null with length zero.
        unsafe {
            (self.connect)(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS_LEN,
                user_ptr,
                user_len,
                auth_ptr,
                auth_len,
            )
        }
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.disconnect)(dbc) }
    }

    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
        let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the text buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.prepare)(stmt, pointer, length) }
    }

    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and every output pointer is
        // valid.
        let return_code = unsafe {
            (self.describe_param)(
                stmt,
                parameter_number,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        (
            return_code,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }

    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.num_params)(stmt, &mut count) };
        (return_code, count)
    }

    fn exec_direct(
        &self,
        stmt: SQLHSTMT,
        text: Option<&mut [u8]>,
        length: SQLINTEGER,
    ) -> SQLRETURN {
        let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the text buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.exec_direct)(stmt, pointer, length) }
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.execute)(stmt) }
    }

    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.more_results)(stmt) }
    }

    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize) {
        let param_data = self.param_data;
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the statement handle is live and the output cell is valid.
        let return_code = unsafe { param_data(stmt, &mut value) };
        (return_code, value as usize)
    }

    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
        let put_data = self.put_data;
        let pointer = data.map_or(std::ptr::null_mut(), |data| data.as_ptr().cast_mut().cast());
        // SAFETY: the statement handle is live and the data pointer is valid
        // for the length the caller chose.
        unsafe { put_data(stmt, pointer, length) }
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.fetch)(stmt) }
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN {
        let bind = self.bind_col;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_retained(
                &self.bound,
                |target_value, buffer_length, indicator_ptr| {
                    bind(
                        stmt,
                        column,
                        target_type,
                        target_value,
                        buffer_length,
                        indicator_ptr,
                    )
                },
                stmt,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            )
        }
    }

    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>) {
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.fetch)(stmt) };
        fetch_bound_values(&self.bound, return_code, stmt)
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> (
        SQLRETURN,
        Vec<BoundValue>,
        Option<SQLULEN>,
        Vec<SQLUSMALLINT>,
    ) {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = self.rowset_size(stmt);
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.fetch_scroll)(stmt, fetch_orientation, fetch_offset) };
        let bindings = if success(return_code) {
            self.bound.snapshot(stmt)
        } else {
            Vec::new()
        };
        (
            return_code,
            bindings,
            self.rowset.fetched(stmt),
            self.rowset.statuses(stmt, rowset_size),
        )
    }

    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = self.rowset_size(stmt);
        let extended_fetch = self.extended_fetch;
        extended_fetch_outcome(
            stmt,
            rowset_size,
            fetch_orientation,
            fetch_offset,
            |orientation, offset, row_count, row_status| {
                // SAFETY: the statement is live and both output buffers are
                // sized for the current rowset.
                unsafe { extended_fetch(stmt, orientation, offset, row_count, row_status) }
            },
            &self.bound,
            &self.rowset,
        )
    }

    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_row_status(stmt).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_rows_fetched(stmt).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN {
        let pointer = self.bound.set_bind_offset(stmt, offset).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN {
        let pointer = self.bound.fetch_bookmark_pointer(stmt, source);
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_FETCH_BOOKMARK_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        value: ParameterValuePointer,
        buffer_length: Option<SQLLEN>,
        indicator: Option<SQLLEN>,
    ) -> SQLRETURN {
        let bind = self.bind_parameter;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind(
                        stmt,
                        parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                value_type,
                value,
                buffer_length,
                indicator,
            )
        }
    }

    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN {
        let bind = self.bind_parameter;
        let (data, indicator) =
            parameter_value_bytes(&binding.value, binding.value_type, binding.parameter_type);
        let parameter = binding.number;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_value_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind(
                        stmt,
                        parameter,
                        binding.input_output_type,
                        binding.value_type,
                        binding.parameter_type,
                        binding.column_size,
                        binding.decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                data,
                indicator,
            )
        }
    }

    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)> {
        self.parameters.read(stmt, parameter)
    }

    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
        let mut handle: SQLHDESC = std::ptr::null_mut();
        // SAFETY: the statement handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_stmt_attr)(
                stmt,
                attribute,
                (&mut handle as *mut SQLHDESC).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, handle)
    }

    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN {
        let pointer = value.map_or(std::ptr::null_mut(), |handle| handle.cast());
        // SAFETY: the statement handle is live and ValuePtr is a handle or null.
        unsafe { (self.set_stmt_attr)(stmt, attribute, pointer, 0, std::ptr::null_mut()) }
    }

    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (
            return_code,
            descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
        )
    }

    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                (&mut value as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, !value.is_null())
    }

    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        let mut buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
        let mut length: SQLINTEGER = 0;
        // SAFETY: the descriptor handle is live and the buffer is writable for
        // the non-negative buffer length.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut length,
            )
        };
        let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            let end = buffer
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(buffer.len());
            Some(decode_ansi(&buffer[..end]))
        } else {
            None
        };
        (return_code, text, length)
    }

    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field_w)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (
            return_code,
            descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
        )
    }

    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field_w)(
                desc,
                rec,
                field,
                (&mut value as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, !value.is_null())
    }

    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        let units = usize::try_from(buffer_length).unwrap_or(0).div_ceil(2) + 1;
        let mut buffer = vec![0u16; units];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut length: SQLINTEGER = 0;
        // SAFETY: the descriptor handle is live and the buffer is writable for
        // the non-negative byte length.
        let return_code = unsafe {
            (self.get_desc_field_w)(desc, rec, field, pointer, buffer_length, &mut length)
        };
        let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            if null_buffer {
                None
            } else {
                let end = buffer
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(buffer.len());
                Some(String::from_utf16_lossy(&buffer[..end]))
            }
        } else {
            None
        };
        (return_code, text, length)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u8]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        let name_pointer = name.map_or(std::ptr::null_mut::<SQLCHAR>(), |buffer| {
            buffer.as_mut_ptr().cast::<SQLCHAR>()
        });
        let string_length_pointer =
            string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let sub_type_pointer =
            sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
        let precision_pointer =
            precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let nullable_pointer =
            nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        // SAFETY: the descriptor handle is live and every output pointer is
        // null or writable for its documented width.
        unsafe {
            (self.get_desc_rec)(
                desc,
                rec,
                name_pointer,
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
            )
        }
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
        let mut units: Vec<SQLWCHAR> = text.to_vec();
        if length == SQL_NTS_LEN as SQLINTEGER {
            units.push(0);
        }
        // SAFETY: the statement handle is live and the buffer is readable for
        // the supplied unit count or NUL-terminated.
        unsafe { (self.exec_direct_w)(stmt, units.as_mut_ptr(), length) }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u16]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        let name_pointer = name.map_or(std::ptr::null_mut::<SQLWCHAR>(), |buffer| {
            buffer.as_mut_ptr()
        });
        let string_length_pointer =
            string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let sub_type_pointer =
            sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
        let precision_pointer =
            precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let nullable_pointer =
            nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        // SAFETY: the descriptor handle is live and every output pointer is
        // null or writable for its documented width.
        unsafe {
            (self.get_desc_rec_w)(
                desc,
                rec,
                name_pointer,
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
            )
        }
    }

    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // The integer value travels in ValuePtr itself.
        let pointer = value as usize as SQLPOINTER;
        // SAFETY: the descriptor handle is live and an integer field ignores the
        // pointer as an address.
        unsafe { (self.set_desc_field)(desc, rec, field, pointer, buffer_length) }
    }

    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let pointer = value.unwrap_or(std::ptr::null_mut());
        // SAFETY: the descriptor handle is live and ValuePtr is an address.
        unsafe { (self.set_desc_field)(desc, rec, field, pointer, 0) }
    }

    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the descriptor handle is live and `text` is readable for its
        // length (it includes the NUL terminator).
        unsafe {
            (self.set_desc_field)(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length)
        }
    }

    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // The integer value travels in ValuePtr itself.
        let pointer = value as usize as SQLPOINTER;
        // SAFETY: the descriptor handle is live and an integer field ignores the
        // pointer as an address.
        unsafe { (self.set_desc_field_w)(desc, rec, field, pointer, buffer_length) }
    }

    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let pointer = value.unwrap_or(std::ptr::null_mut());
        // SAFETY: the descriptor handle is live and ValuePtr is an address.
        unsafe { (self.set_desc_field_w)(desc, rec, field, pointer, 0) }
    }

    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the descriptor handle is live and `text` is readable for its
        // unit length (it includes the NUL unit).
        unsafe {
            (self.set_desc_field_w)(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn set_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<SQLPOINTER>,
        string_length_ptr: Option<SQLPOINTER>,
        indicator_ptr: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let data = data_ptr.unwrap_or(std::ptr::null_mut());
        let string_length = string_length_ptr
            .unwrap_or(std::ptr::null_mut())
            .cast::<SQLLEN>();
        let indicator = indicator_ptr
            .unwrap_or(std::ptr::null_mut())
            .cast::<SQLLEN>();
        // SAFETY: the descriptor handle is live; the pointers are caller-owned
        // addresses that SQLSetDescRec stores without dereferencing.
        unsafe {
            (self.set_desc_rec)(
                desc,
                rec,
                type_code,
                sub_type,
                length,
                precision,
                scale,
                data,
                string_length,
                indicator,
            )
        }
    }

    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
        // SAFETY: both descriptor handles are live.
        unsafe { (self.copy_desc)(source, target) }
    }

    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.num_result_cols)(stmt, &mut count) };
        (return_code, count)
    }

    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live; the driver must not write
        // through the null output pointer.
        unsafe { (self.num_result_cols)(stmt, std::ptr::null_mut()) }
    }

    fn describe_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (
        SQLRETURN,
        Option<String>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    ) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length];
        let pointer = if null_name {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut name_length: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` (or null when `null_name`), and the output pointers
        // are valid.
        let return_code = unsafe {
            (self.describe_col)(
                stmt,
                column,
                pointer,
                buffer_length,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        let name = describe_col_name(return_code, null_name, &buffer);
        (
            return_code,
            name,
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }

    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut value: SQLLEN = 0;
        // SAFETY: the statement handle is live and the numeric output pointer
        // is valid; the character arguments are null and unused.
        let return_code = unsafe {
            (self.col_attribute)(
                stmt,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            )
        };
        (return_code, value)
    }

    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut string_length: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the character buffer is
        // writable for `buffer_length` (or null), and the output pointers are
        // valid.
        let return_code = unsafe {
            (self.col_attribute)(
                stmt,
                column,
                field,
                pointer,
                buffer_length,
                &mut string_length,
                std::ptr::null_mut(),
            )
        };
        let text = attribute_text(return_code, null_buffer, &buffer);
        (return_code, text, string_length)
    }

    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        let units = usize::try_from(buffer_length)
            .unwrap_or(0)
            .div_ceil(2)
            .max(1);
        let mut buffer = vec![0u16; units];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut string_length: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the character buffer is
        // writable for `buffer_length` bytes (or null), and the output
        // pointers are valid.
        let return_code = unsafe {
            (self.col_attribute_w)(
                stmt,
                column,
                field,
                pointer,
                buffer_length,
                &mut string_length,
                std::ptr::null_mut(),
            )
        };
        let text = attribute_text_wide(return_code, null_buffer, &buffer);
        (return_code, text, string_length)
    }

    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
        let mut count: SQLLEN = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.row_count)(stmt, &mut count) };
        (return_code, count)
    }

    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.get_type_info)(stmt, data_type) }
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut table_type: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (table_type_ptr, table_type_len) = table_type.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.tables)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                table_type_ptr,
                table_type_len,
            )
        }
    }

    fn columns(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.columns)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.primary_keys)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &self,
        stmt: SQLHSTMT,
        mut pk_catalog: FilterArg,
        mut pk_schema: FilterArg,
        mut pk_table: FilterArg,
        mut fk_catalog: FilterArg,
        mut fk_schema: FilterArg,
        mut fk_table: FilterArg,
    ) -> SQLRETURN {
        let (pk_catalog_ptr, pk_catalog_len) = pk_catalog.pointer_length();
        let (pk_schema_ptr, pk_schema_len) = pk_schema.pointer_length();
        let (pk_table_ptr, pk_table_len) = pk_table.pointer_length();
        let (fk_catalog_ptr, fk_catalog_len) = fk_catalog.pointer_length();
        let (fk_schema_ptr, fk_schema_len) = fk_schema.pointer_length();
        let (fk_table_ptr, fk_table_len) = fk_table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.foreign_keys)(
                stmt,
                pk_catalog_ptr,
                pk_catalog_len,
                pk_schema_ptr,
                pk_schema_len,
                pk_table_ptr,
                pk_table_len,
                fk_catalog_ptr,
                fk_catalog_len,
                fk_schema_ptr,
                fk_schema_len,
                fk_table_ptr,
                fk_table_len,
            )
        }
    }

    fn statistics(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.statistics)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                unique,
                reserved,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn special_columns(
        &self,
        stmt: SQLHSTMT,
        identifier_type: SQLSMALLINT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.special_columns)(
                stmt,
                identifier_type,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                scope,
                nullable,
            )
        }
    }

    fn procedures(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut proc: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (proc_ptr, proc_len) = proc.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.procedures)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                proc_ptr,
                proc_len,
            )
        }
    }

    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut proc: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (proc_ptr, proc_len) = proc.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.procedure_columns)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                proc_ptr,
                proc_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.table_privileges)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
            )
        }
    }

    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.column_privileges)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        let mut buffer = info_buffer(info_type, buffer_length, null_value);
        let pointer = if null_value {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the connection handle is live; the buffer is writable for the
        // InfoType's C width (or null) and the length pointer is valid.
        let return_code =
            unsafe { (self.get_info)(dbc, info_type, pointer, buffer_length, &mut length) };
        (return_code, buffer, length)
    }

    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
        let mut buffer = function_buffer(function_id);
        // SAFETY: the connection handle is live and the buffer is sized for the
        // selector's array (or one element for an individual id).
        let return_code = unsafe { (self.get_functions)(dbc, function_id, buffer.as_mut_ptr()) };
        (return_code, buffer)
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length.max(1)];
        let pointer = buffer.as_mut_ptr().cast();
        let mut indicator: SQLLEN = 0;
        // SAFETY: the statement handle is live, the target buffer is writable
        // for `buffer_length` (or one byte at length 0), and the indicator
        // pointer is valid.
        let return_code = unsafe {
            (self.get_data)(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                &mut indicator,
            )
        };
        get_data_outcome(return_code, indicator, &buffer)
    }

    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>) {
        let mut buffer = target_buffer(target_type, buffer_length);
        let pointer = if buffer.is_empty() {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut indicator: SQLLEN = 0;
        let indicator_ptr: *mut SQLLEN = if null_indicator {
            std::ptr::null_mut()
        } else {
            &mut indicator
        };
        // SAFETY: the statement handle is live, the target buffer is writable
        // for the C target's size, and a non-null indicator pointer is valid.
        let return_code = unsafe {
            (self.get_data)(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                indicator_ptr,
            )
        };
        (return_code, indicator, buffer)
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.free_stmt)(stmt, option) };
        if success(return_code) && (option == SQL_UNBIND || option == SQL_DROP) {
            self.bound.remove_statement(stmt);
            self.rowset.remove_statement(stmt);
        }
        return_code
    }

    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.close_cursor)(stmt) }
    }

    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        let pointer = name.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the name buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.set_cursor_name)(stmt, pointer, name_length) }
    }

    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        let pointer = name.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
        // SAFETY: the statement handle is live and the name buffer (when
        // present) is readable for the supplied unit count or NUL-terminated.
        unsafe { (self.set_cursor_name_w)(stmt, pointer, name_length) }
    }

    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_with(buffer_length, null_name, |pointer, length, name_length| {
            // SAFETY: the statement handle is live, the name buffer is writable
            // for `buffer_length` (or null when requested), and the output
            // pointer is valid.
            unsafe { (self.get_cursor_name)(stmt, pointer, length, name_length) }
        })
    }

    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_w_with(buffer_length, null_name, |pointer, length, name_length| {
            // SAFETY: the statement handle is live, the name buffer is writable
            // for `buffer_length` units (or null when requested), and the
            // output pointer is valid.
            unsafe { (self.get_cursor_name_w)(stmt, pointer, length, name_length) }
        })
    }

    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_with(
            text,
            text_length,
            buffer_length,
            null_output,
            |input, in_length, output, out_length, text_length_2| {
                // SAFETY: the connection handle is live, the input buffer is
                // readable for `in_length` (or NUL-terminated), the output
                // buffer is writable for `out_length` when non-null, and the
                // length pointer is valid.
                unsafe {
                    (self.native_sql)(dbc, input, in_length, output, out_length, text_length_2)
                }
            },
        )
    }

    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_w_with(
            text,
            text_length,
            buffer_length,
            null_output,
            |input, in_length, output, out_length, text_length_2| {
                // SAFETY: the connection handle is live, the input buffer is
                // readable for `in_length` (or NUL-terminated), the output
                // buffer is writable for `out_length` when non-null, and the
                // length pointer is valid.
                unsafe {
                    (self.native_sql_w)(dbc, input, in_length, output, out_length, text_length_2)
                }
            },
        )
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        let return_code = unsafe { (self.free)(handle_type, handle) };
        if handle_type == SQL_HANDLE_STMT && success(return_code) {
            self.bound.remove_statement(handle);
            self.rowset.remove_statement(handle);
        }
        return_code
    }

    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.cancel_handle)(handle_type, handle) }
    }

    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.cancel)(statement) }
    }

    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN {
        let pointer = async_ret_code.map_or(std::ptr::null_mut(), |code| code as *mut SQLRETURN);
        // SAFETY: the handle is live and the optional output cell is writable.
        unsafe { (self.complete_async)(handle_type, handle, pointer) }
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; DIAG_MESSAGE_LENGTH];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
        }
        let length = usize::try_from(length).unwrap_or(0).min(message.len());
        format!(
            "{}: {}",
            String::from_utf8_lossy(&state[..5]),
            String::from_utf8_lossy(&message[..length])
        )
    }

    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; DIAG_MESSAGE_LENGTH];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                record,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
            .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
        (return_code, sql_state)
    }

    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        let mut count: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
        let return_code = unsafe {
            (self.get_diag_field)(
                handle_type,
                handle,
                0,
                SQL_DIAG_NUMBER,
                &mut count as *mut SQLINTEGER as SQLPOINTER,
                std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
                &mut length,
            )
        };
        (return_code, count)
    }

    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN) {
        let mut count: SQLLEN = 0;
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the buffer is sized for the SQLLEN diagnostic field.
        let return_code = unsafe {
            (self.get_diag_field)(
                handle_type,
                handle,
                0,
                SQL_DIAG_CURSOR_ROW_COUNT,
                &mut count as *mut SQLLEN as SQLPOINTER,
                std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
                &mut length,
            )
        };
        (return_code, count)
    }
}

/// Which SDK surface the harness drives.
#[derive(Clone, Debug)]
pub enum DriverMode {
    /// The linked SDK library (rlib).
    Library,
    /// A built driver DLL loaded at runtime.
    Dll(PathBuf),
}

impl DriverMode {
    /// The driver for this mode, shared by the CLI's lifecycle and replay runs.
    pub fn driver(&self) -> Result<Box<dyn DriverApi>, String> {
        match self {
            Self::Library => Ok(Box::new(LibraryDriver::default())),
            Self::Dll(path) => Ok(Box::new(DllDriver::load(path)?)),
        }
    }
}

/// Run the full lifecycle against each command and report per-sidecar results.
pub fn run_commands(mode: &DriverMode, commands: &[String]) -> Vec<(String, Result<(), String>)> {
    let driver = match mode.driver() {
        Ok(driver) => driver,
        Err(error) => {
            return commands
                .iter()
                .map(|command| (command.clone(), Err(error.clone())))
                .collect();
        }
    };

    commands
        .iter()
        .map(|command| {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let config = SidecarConfig::from_command(command);
                run_ok_path(
                    driver.as_ref(),
                    &config,
                    Expectations {
                        report: false,
                        pidfile: false,
                        mock: true,
                    },
                );
            }));
            (
                command.clone(),
                outcome.map_err(|payload| panic_message(payload.as_ref())),
            )
        })
        .collect()
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}

// -------------------------------------------------------------------------
// Library-level ODBC wrappers
// -------------------------------------------------------------------------

/// `SQLAllocHandle`.
pub fn alloc_handle(handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
    let mut output: SQLHANDLE = std::ptr::null_mut();
    // SAFETY: the input handle is valid for the handle type and the output
    // pointer is valid.
    let return_code = unsafe { SQLAllocHandle(handle_type, input, &mut output) };
    (return_code, output)
}

pub fn alloc_env() -> SQLHENV {
    let (return_code, env) = alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(
        return_code, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    assert!(!env.is_null());
    env
}

pub fn alloc_connect(env: SQLHENV) -> SQLHDBC {
    let (return_code, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC) failed");
    assert!(!dbc.is_null());
    dbc
}

/// `SQLSetEnvAttr`.
pub fn set_env_attr(env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is the integer value itself.
    unsafe { SQLSetEnvAttr(env, attribute, value as SQLPOINTER, 0) }
}

/// `SQLSetConnectAttr` with the raw `ValuePtr` and `StringLength`.
pub fn set_connect_attr(
    dbc: SQLHDBC,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is forwarded as captured; the
    // caller owns whatever it points at.
    unsafe { SQLSetConnectAttr(dbc, attribute, value, string_length) }
}

/// `SQLGetDiagField` for `SQL_DIAG_NUMBER`.
pub fn get_diag_field(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
    let mut count: SQLINTEGER = 0;
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            0,
            SQL_DIAG_NUMBER,
            &mut count as *mut SQLINTEGER as SQLPOINTER,
            std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, count)
}

/// `SQLGetDiagField` for `SQL_DIAG_CURSOR_ROW_COUNT`.
pub fn get_diag_cursor_row_count(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> (SQLRETURN, SQLLEN) {
    let mut count: SQLLEN = 0;
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for the SQLLEN diagnostic field.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            0,
            SQL_DIAG_CURSOR_ROW_COUNT,
            &mut count as *mut SQLLEN as SQLPOINTER,
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, count)
}

pub fn driver_connect(dbc: SQLHDBC, input: &mut [u8], out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, out_len)
}

/// `SQLConnect`. `user` and `auth` are null when not supplied.
pub fn connect(
    dbc: SQLHDBC,
    server: &mut [u8],
    user: Option<&mut [u8]>,
    auth: Option<&mut [u8]>,
) -> SQLRETURN {
    let (user_ptr, user_len) = connect_argument(user);
    let (auth_ptr, auth_len) = connect_argument(auth);
    // SAFETY: the server buffer is NUL-terminated; user and auth are either
    // NUL-terminated or null with length zero.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user_ptr,
            user_len,
            auth_ptr,
            auth_len,
        )
    }
}

fn connect_argument(value: Option<&mut [u8]>) -> (*mut SQLCHAR, SQLSMALLINT) {
    match value {
        Some(bytes) => (bytes.as_mut_ptr(), SQL_NTS_LEN),
        None => (std::ptr::null_mut(), 0),
    }
}

pub fn disconnect(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLDisconnect(dbc) }
}

/// `SQLPrepare`. `text` is null when the caller supplies a null
/// `StatementText` pointer.
pub fn prepare(stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
    let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the text buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLPrepare(stmt, pointer, length) }
}

/// `SQLExecDirect`. `text` is null when the caller supplies a null
/// `StatementText` pointer.
pub fn exec_direct(stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
    let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the text buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLExecDirect(stmt, pointer, length) }
}

/// `SQLExecute`: execute the query stored by `SQLPrepare`.
pub fn execute(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLExecute(stmt) }
}

/// `SQLMoreResults`: advance to the next result set or row count of a batch.
pub fn more_results(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLMoreResults(stmt) }
}

/// `SQLParamData`: the return code and the `ValuePtrPtr` token.
pub fn param_data(stmt: SQLHSTMT) -> (SQLRETURN, usize) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the statement handle is live and the output cell is valid.
    let return_code = unsafe { SQLParamData(stmt, &mut value) };
    (return_code, value as usize)
}

/// `SQLPutData`. A null `data` passes a null `DataPtr` (for `SQL_NULL_DATA`).
pub fn put_data(stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
    let pointer = data.map_or(std::ptr::null_mut(), |data| data.as_ptr().cast_mut().cast());
    // SAFETY: the statement handle is live and the pointer is valid for the
    // length the caller chose.
    unsafe { SQLPutData(stmt, pointer, length) }
}

/// `SQLBindParameter`. A null `value` is a NULL or data-at-execution parameter
/// when the indicator says so; it is not an unbind.
#[allow(clippy::too_many_arguments)]
pub fn bind_parameter(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    value: *mut std::ffi::c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the caller keeps the value and
    // indicator buffers valid while the binding is in effect.
    unsafe {
        SQLBindParameter(
            stmt,
            parameter_number,
            input_output_type,
            value_type,
            parameter_type,
            column_size,
            decimal_digits,
            value,
            buffer_length,
            indicator,
        )
    }
}

/// `SQLGetStmtAttr` with a `SQLHDESC` output buffer.
pub fn get_stmt_attr_handle(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
    let mut handle: SQLHDESC = std::ptr::null_mut();
    // SAFETY: the statement handle is live and the output buffer is valid for
    // the SQLULEN width the descriptor attributes use.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            (&mut handle as *mut SQLHDESC).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, handle)
}

/// `SQLSetStmtAttr` with a descriptor (or null) `ValuePtr`.
pub fn set_stmt_attr_handle(
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    value: Option<SQLHDESC>,
) -> SQLRETURN {
    let pointer = value.map_or(std::ptr::null_mut(), |handle| handle.cast());
    // SAFETY: the statement handle is live and ValuePtr is a handle or null.
    unsafe { SQLSetStmtAttr(stmt, attribute, pointer, 0) }
}

/// The C width an integer descriptor field's documented type names.
fn descriptor_numeric_width(field: SQLUSMALLINT) -> usize {
    match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_NULLABLE
        | SQL_DESC_UNSIGNED
        | SQL_DESC_SEARCHABLE
        | SQL_DESC_FIXED_PREC_SCALE
        | SQL_DESC_UNNAMED
        | SQL_DESC_PARAMETER_TYPE => std::mem::size_of::<SQLUSMALLINT>(),
        SQL_DESC_BIND_TYPE
        | SQL_DESC_AUTO_UNIQUE_VALUE
        | SQL_DESC_CASE_SENSITIVE
        | SQL_DESC_DATETIME_INTERVAL_PRECISION
        | SQL_DESC_DISPLAY_SIZE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_UPDATABLE => std::mem::size_of::<SQLUINTEGER>(),
        _ => std::mem::size_of::<SQLULEN>(),
    }
}

/// Interpret a zeroed pointer-sized buffer at a descriptor field's documented
/// width, sign-extending a narrower integer.
fn descriptor_numeric_value(
    field: SQLUSMALLINT,
    buffer: &[u8; std::mem::size_of::<SQLLEN>()],
) -> SQLLEN {
    match descriptor_numeric_width(field) {
        width if width == std::mem::size_of::<SQLUSMALLINT>() => {
            i16::from_ne_bytes([buffer[0], buffer[1]]) as SQLLEN
        }
        width if width == std::mem::size_of::<SQLUINTEGER>() => {
            i32::from_ne_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as SQLLEN
        }
        _ => SQLLEN::from_ne_bytes(*buffer),
    }
}

/// `SQLGetDescField` for a numeric field, read at its documented width.
pub fn get_desc_field_numeric(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer-sized integer.
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (
        return_code,
        descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
    )
}

/// `SQLGetDescField` for a pointer field: whether the returned pointer is
/// non-null.
pub fn get_desc_field_pointer(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, bool) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            (&mut value as *mut SQLPOINTER).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, !value.is_null())
}

/// `SQLGetDescField` for a character field: the decoded text and the
/// untruncated `StringLengthPtr`.
pub fn get_desc_field_character(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    buffer_length: SQLINTEGER,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let mut buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
    let mut length: SQLINTEGER = 0;
    // SAFETY: the descriptor handle is live and the buffer is writable for the
    // non-negative buffer length (a negative length writes nothing).
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            buffer_length,
            &mut length,
        )
    };
    let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        let end = buffer
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(buffer.len());
        Some(decode_ansi(&buffer[..end]))
    } else {
        None
    };
    (return_code, text, length)
}

/// `SQLGetDescFieldW` for a numeric field, read at its documented width.
pub fn get_desc_field_numeric_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer-sized integer.
    let return_code = unsafe {
        SQLGetDescFieldW(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (
        return_code,
        descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
    )
}

/// `SQLGetDescFieldW` for a pointer field: whether the returned pointer is
/// non-null.
pub fn get_desc_field_pointer_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, bool) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    let return_code = unsafe {
        SQLGetDescFieldW(
            desc,
            rec,
            field,
            (&mut value as *mut SQLPOINTER).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, !value.is_null())
}

/// `SQLGetDescFieldW` for a character field: the decoded UTF-16LE text (`None`
/// for a null buffer) and the untruncated byte `StringLengthPtr`.
pub fn get_desc_field_character_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    buffer_length: SQLINTEGER,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let units = usize::try_from(buffer_length).unwrap_or(0).div_ceil(2) + 1;
    let mut buffer = vec![0u16; units];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut length: SQLINTEGER = 0;
    // SAFETY: the descriptor handle is live and the buffer is writable for the
    // non-negative byte length (a negative length writes nothing).
    let return_code =
        unsafe { SQLGetDescFieldW(desc, rec, field, pointer, buffer_length, &mut length) };
    let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        if null_buffer {
            None
        } else {
            let end = buffer
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(buffer.len());
            Some(String::from_utf16_lossy(&buffer[..end]))
        }
    } else {
        None
    };
    (return_code, text, length)
}

/// `SQLGetDescRec`: the seven record fields. `None` suppresses an output.
#[allow(clippy::too_many_arguments)]
pub fn get_desc_rec(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    name: Option<&mut [u8]>,
    buffer_length: SQLSMALLINT,
    string_length: Option<&mut SQLSMALLINT>,
    type_: Option<&mut SQLSMALLINT>,
    sub_type: Option<&mut SQLSMALLINT>,
    length: Option<&mut SQLLEN>,
    precision: Option<&mut SQLSMALLINT>,
    scale: Option<&mut SQLSMALLINT>,
    nullable: Option<&mut SQLSMALLINT>,
) -> SQLRETURN {
    let name_pointer = name.map_or(std::ptr::null_mut::<SQLCHAR>(), |buffer| {
        buffer.as_mut_ptr().cast::<SQLCHAR>()
    });
    let string_length_pointer =
        string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let sub_type_pointer = sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
    let precision_pointer =
        precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let nullable_pointer = nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    // SAFETY: the descriptor handle is live and every output pointer is null or
    // writable for its documented width.
    unsafe {
        SQLGetDescRec(
            desc,
            rec,
            name_pointer,
            buffer_length,
            string_length_pointer,
            type_pointer,
            sub_type_pointer,
            length_pointer,
            precision_pointer,
            scale_pointer,
            nullable_pointer,
        )
    }
}

/// `SQLGetDescRecW`: the seven record fields, with a UTF-16LE name whose
/// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` units. `None` suppresses an
/// output.
#[allow(clippy::too_many_arguments)]
pub fn get_desc_rec_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    name: Option<&mut [u16]>,
    buffer_length: SQLSMALLINT,
    string_length: Option<&mut SQLSMALLINT>,
    type_: Option<&mut SQLSMALLINT>,
    sub_type: Option<&mut SQLSMALLINT>,
    length: Option<&mut SQLLEN>,
    precision: Option<&mut SQLSMALLINT>,
    scale: Option<&mut SQLSMALLINT>,
    nullable: Option<&mut SQLSMALLINT>,
) -> SQLRETURN {
    let name_pointer = name.map_or(std::ptr::null_mut::<SQLWCHAR>(), |buffer| {
        buffer.as_mut_ptr()
    });
    let string_length_pointer =
        string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let sub_type_pointer = sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
    let precision_pointer =
        precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let nullable_pointer = nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    // SAFETY: the descriptor handle is live and every output pointer is null or
    // writable for its documented width.
    unsafe {
        SQLGetDescRecW(
            desc,
            rec,
            name_pointer,
            buffer_length,
            string_length_pointer,
            type_pointer,
            sub_type_pointer,
            length_pointer,
            precision_pointer,
            scale_pointer,
            nullable_pointer,
        )
    }
}

/// `SQLExecDirectW`: UTF-16LE text and a `SQLWCHAR`-unit length.
pub fn exec_direct_w(stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
    let mut units: Vec<SQLWCHAR> = text.to_vec();
    if length == SQL_NTS_LEN as SQLINTEGER {
        units.push(0);
    }
    // SAFETY: the statement handle is live and the buffer is readable for the
    // supplied unit count or NUL-terminated.
    unsafe { SQLExecDirectW(stmt, units.as_mut_ptr(), length) }
}

/// `SQLSetDescField` for an integer field: the value travels in `ValuePtr`
/// itself and `buffer_length` is passed through.
pub fn set_desc_field_numeric(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLLEN,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    let pointer = value as usize as SQLPOINTER;
    // SAFETY: the descriptor handle is live and an integer field ignores the
    // pointer as an address.
    unsafe { SQLSetDescField(desc, rec, field, pointer, buffer_length) }
}

/// `SQLSetDescField` for a pointer field: `None` passes a null `ValuePtr`.
pub fn set_desc_field_pointer(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: Option<SQLPOINTER>,
) -> SQLRETURN {
    let pointer = value.unwrap_or(std::ptr::null_mut());
    // SAFETY: the descriptor handle is live and ValuePtr is an address.
    unsafe { SQLSetDescField(desc, rec, field, pointer, 0) }
}

/// `SQLSetDescField` for an ANSI character field. `text` includes its NUL
/// terminator; `buffer_length` is the recorded byte count.
pub fn set_desc_field_character(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    text: &[u8],
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the descriptor handle is live and `text` is readable for its
    // length (it includes the NUL terminator).
    unsafe { SQLSetDescField(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length) }
}

/// `SQLSetDescRec`: write one descriptor record's fields; `None` passes a null
/// pointer for each of the three deferred pointer arguments.
#[allow(clippy::too_many_arguments)]
pub fn set_desc_rec(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_ptr: Option<SQLPOINTER>,
    string_length_ptr: Option<SQLPOINTER>,
    indicator_ptr: Option<SQLPOINTER>,
) -> SQLRETURN {
    let data = data_ptr.unwrap_or(std::ptr::null_mut());
    let string_length = string_length_ptr
        .unwrap_or(std::ptr::null_mut())
        .cast::<SQLLEN>();
    let indicator = indicator_ptr
        .unwrap_or(std::ptr::null_mut())
        .cast::<SQLLEN>();
    // SAFETY: the descriptor handle is live; the pointers are caller-owned
    // addresses that SQLSetDescRec stores without dereferencing.
    unsafe {
        SQLSetDescRec(
            desc,
            rec,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data,
            string_length,
            indicator,
        )
    }
}

/// `SQLCopyDesc`: copy every descriptor field from `source` to `target`
/// except `SQL_DESC_ALLOC_TYPE`.
pub fn copy_desc(source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
    // SAFETY: both descriptor handles are live.
    unsafe { SQLCopyDesc(source, target) }
}

/// `SQLSetDescFieldW` for an integer field: the value travels in `ValuePtr`
/// itself and `buffer_length` is passed through.
pub fn set_desc_field_numeric_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLLEN,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    let pointer = value as usize as SQLPOINTER;
    // SAFETY: the descriptor handle is live and an integer field ignores the
    // pointer as an address.
    unsafe { SQLSetDescFieldW(desc, rec, field, pointer, buffer_length) }
}

/// `SQLSetDescFieldW` for a pointer field: `None` passes a null `ValuePtr`.
pub fn set_desc_field_pointer_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: Option<SQLPOINTER>,
) -> SQLRETURN {
    let pointer = value.unwrap_or(std::ptr::null_mut());
    // SAFETY: the descriptor handle is live and ValuePtr is an address.
    unsafe { SQLSetDescFieldW(desc, rec, field, pointer, 0) }
}

/// `SQLSetDescFieldW` for a character field. `text` includes its NUL unit;
/// `buffer_length` is the recorded UTF-16LE byte count.
pub fn set_desc_field_character_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    text: &[u16],
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the descriptor handle is live and `text` is readable for its
    // unit length (it includes the NUL unit).
    unsafe { SQLSetDescFieldW(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length) }
}

/// `SQLNumParams`: the return code and the reported parameter count.
pub fn num_params(stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
    let mut count: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLNumParams(stmt, &mut count) };
    (return_code, count)
}

/// `SQLDescribeParam`: the return code, data type, column size, decimal digits,
/// and nullability. Outputs are zero when the call fails.
#[allow(clippy::type_complexity)]
pub fn describe_param(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
    let mut data_type: SQLSMALLINT = 0;
    let mut column_size: SQLULEN = 0;
    let mut decimal_digits: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and every output pointer is valid.
    let return_code = unsafe {
        SQLDescribeParam(
            stmt,
            parameter_number,
            &mut data_type,
            &mut column_size,
            &mut decimal_digits,
            &mut nullable,
        )
    };
    (
        return_code,
        data_type,
        column_size,
        decimal_digits,
        nullable,
    )
}

/// `SQLFetch`.
pub fn fetch(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFetch(stmt) }
}

/// `SQLFetchScroll`.
pub fn fetch_scroll(
    stmt: SQLHSTMT,
    fetch_orientation: SQLSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFetchScroll(stmt, fetch_orientation, fetch_offset) }
}

/// `SQLExtendedFetch`.
pub fn extended_fetch(
    stmt: SQLHSTMT,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    let mut row_count: SQLULEN = 0;
    let mut statuses = vec![0u16; current_rowset_size(stmt)];
    // SAFETY: the statement handle is live and both output buffers are sized
    // for the current rowset.
    unsafe {
        SQLExtendedFetch(
            stmt,
            fetch_orientation,
            fetch_offset,
            &mut row_count,
            statuses.as_mut_ptr(),
        )
    }
}

/// Run one `SQLExtendedFetch` and collect its outputs. The caller supplies the
/// rowset size read through its own driver, because a DLL-backed call cannot use
/// the linked library's registry.
fn extended_fetch_outcome(
    stmt: SQLHSTMT,
    rowset_size: usize,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
    call: impl FnOnce(SQLUSMALLINT, SQLLEN, *mut SQLULEN, *mut SQLUSMALLINT) -> SQLRETURN,
    bound: &BoundBuffers,
    rowset: &RowsetBuffers,
) -> ExtendedFetchOutcome {
    let mut row_count: SQLULEN = 0;
    let mut row_status = vec![0u16; rowset_size];
    let return_code = call(
        fetch_orientation,
        fetch_offset,
        &mut row_count,
        row_status.as_mut_ptr(),
    );
    let bindings = if success(return_code) {
        bound.snapshot(stmt)
    } else {
        Vec::new()
    };
    ExtendedFetchOutcome {
        return_code,
        bindings,
        row_count,
        row_status,
        stmt_rows_fetched: rowset.fetched(stmt),
        stmt_row_status: rowset.statuses(stmt, rowset_size),
    }
}

/// `SQLSetStmtAttr` with a pointer `ValuePtr`.
fn set_stmt_attr_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, pointer: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and `pointer` is a retained cell.
    unsafe { SQLSetStmtAttr(stmt, attribute, pointer, 0) }
}

/// `SQLSetStmtAttr` with the raw `ValuePtr` and `StringLength`.
pub fn set_stmt_attr(
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the statement handle is live and ValuePtr is forwarded as
    // captured; the caller owns whatever it points at.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, string_length) }
}

/// `SQLNumResultCols`: the return code and the reported column count.
pub fn num_result_cols(stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
    let mut count: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLNumResultCols(stmt, &mut count) };
    (return_code, count)
}

/// `SQLNumResultCols` with a null `ColumnCountPtr`: the return code.
pub fn num_result_cols_null_output(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live; the driver must not write through
    // the null output pointer.
    unsafe { SQLNumResultCols(stmt, std::ptr::null_mut()) }
}

/// `SQLDescribeCol`: the return code plus the name, untruncated name length,
/// concise type, column size, decimal digits, and nullability.
#[allow(clippy::type_complexity)]
pub fn describe_col(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (
    SQLRETURN,
    Option<String>,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLULEN,
    SQLSMALLINT,
    SQLSMALLINT,
) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut name_length: SQLSMALLINT = 0;
    let mut data_type: SQLSMALLINT = 0;
    let mut column_size: SQLULEN = 0;
    let mut decimal_digits: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the name buffer is writable for
    // `buffer_length` (or null when `null_name`), and the output pointers are
    // valid.
    let return_code = unsafe {
        SQLDescribeCol(
            stmt,
            column,
            pointer,
            buffer_length,
            &mut name_length,
            &mut data_type,
            &mut column_size,
            &mut decimal_digits,
            &mut nullable,
        )
    };
    let name = describe_col_name(return_code, null_name, &buffer);
    (
        return_code,
        name,
        name_length,
        data_type,
        column_size,
        decimal_digits,
        nullable,
    )
}

/// Decode a described column name from its ANSI buffer. A null name buffer
/// yields no name even though the length is still reported.
fn describe_col_name(return_code: SQLRETURN, null_name: bool, buffer: &[u8]) -> Option<String> {
    if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    Some(decode_ansi(&buffer[..length]))
}

/// `SQLColAttribute` for a numeric field: the return code and the value.
pub fn col_attribute_numeric(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut value: SQLLEN = 0;
    // SAFETY: the statement handle is live and the numeric output pointer is
    // valid; the character arguments are null and unused.
    let return_code = unsafe {
        SQLColAttribute(
            stmt,
            column,
            field,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut value,
        )
    };
    (return_code, value)
}

/// `SQLColAttribute` for a character field: the return code, the text (`None`
/// for a null `CharacterAttributePtr`), and the untruncated length.
pub fn col_attribute_character(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut string_length: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the character buffer is writable
    // for `buffer_length` (or null), and the output pointers are valid.
    let return_code = unsafe {
        SQLColAttribute(
            stmt,
            column,
            field,
            pointer,
            buffer_length,
            &mut string_length,
            std::ptr::null_mut(),
        )
    };
    let text = attribute_text(return_code, null_buffer, &buffer);
    (return_code, text, string_length)
}

/// `SQLColAttributeW` for a character field: the return code, the decoded
/// UTF-16LE text (`None` for a null `CharacterAttributePtr`), and the
/// untruncated byte `StringLengthPtr`.
pub fn col_attribute_character_w(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let units = usize::try_from(buffer_length)
        .unwrap_or(0)
        .div_ceil(2)
        .max(1);
    let mut buffer = vec![0u16; units];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut string_length: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the character buffer is writable
    // for `buffer_length` bytes (or null), and the output pointers are valid.
    let return_code = unsafe {
        SQLColAttributeW(
            stmt,
            column,
            field,
            pointer,
            buffer_length,
            &mut string_length,
            std::ptr::null_mut(),
        )
    };
    let text = attribute_text_wide(return_code, null_buffer, &buffer);
    (return_code, text, string_length)
}

/// `SQLRowCount`: the return code and the cached row count.
pub fn row_count(stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
    let mut count: SQLLEN = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLRowCount(stmt, &mut count) };
    (return_code, count)
}

/// `SQLGetTypeInfo`: the catalog result set is read with the existing metadata
/// and fetch methods.
pub fn get_type_info(stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLGetTypeInfo(stmt, data_type) }
}

/// `SQLTables`: the catalog result set is read with the existing metadata and
/// fetch methods. Each filter carries its null/NTS/explicit shape.
pub fn tables(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut table_type: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (table_type_ptr, table_type_len) = table_type.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLTables(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            table_type_ptr,
            table_type_len,
        )
    }
}

/// `SQLColumns`: the catalog result set is read with the existing metadata and
/// fetch methods. Each filter carries its null/NTS/explicit shape.
pub fn columns(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLColumns(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLPrimaryKeys`: the catalog result set is read with the existing metadata
/// and fetch methods. The catalog/schema filters carry their null/NTS/explicit
/// shape; the table filter is required.
pub fn primary_keys(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLPrimaryKeys(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
        )
    }
}

/// `SQLStatistics`: the catalog result set is read with the existing metadata
/// and fetch methods. The catalog/schema filters carry their null/NTS/explicit
/// shape; the table filter is required. `unique` and `reserved` are forwarded.
pub fn statistics(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLStatistics(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            unique,
            reserved,
        )
    }
}

/// `SQLSpecialColumns`: the catalog result set is read with the existing
/// metadata and fetch methods. The catalog/schema filters carry their
/// null/NTS/explicit shape; the table filter is required. `identifier_type`,
/// `scope`, and `nullable` are forwarded.
#[allow(clippy::too_many_arguments)]
pub fn special_columns(
    stmt: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLSpecialColumns(
            stmt,
            identifier_type,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            scope,
            nullable,
        )
    }
}

/// `SQLProcedures`: the catalog result set is read with the existing metadata
/// and fetch methods. All three filters carry their null/NTS/explicit shape;
/// the catalog is a literal value and the schema/procedure names are patterns
/// the backend interprets.
pub fn procedures(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut proc: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (proc_ptr, proc_len) = proc.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLProcedures(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            proc_ptr,
            proc_len,
        )
    }
}

/// `SQLProcedureColumns`: the catalog result set is read with the existing
/// metadata and fetch methods. All four filters carry their null/NTS/explicit
/// shape; the catalog is a literal value and the schema/procedure/column names
/// are patterns the backend interprets.
pub fn procedure_columns(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut proc: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (proc_ptr, proc_len) = proc.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLProcedureColumns(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            proc_ptr,
            proc_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLTablePrivileges`: the catalog result set is read with the existing
/// metadata and fetch methods. All three filters carry their null/NTS/explicit
/// shape; the catalog is a literal value and the schema/table names are
/// patterns the backend interprets.
pub fn table_privileges(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLTablePrivileges(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
        )
    }
}

/// `SQLColumnPrivileges`: the catalog result set is read with the existing
/// metadata and fetch methods. All four filters carry their null/NTS/explicit
/// shape; the catalog, schema, and table names are literal values and the
/// column name is a pattern the backend interprets.
pub fn column_privileges(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer
    // is readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLColumnPrivileges(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLForeignKeys`: the catalog result set is read with the existing metadata
/// and fetch methods. All six filters carry their null/NTS/explicit shape.
#[allow(clippy::too_many_arguments)]
pub fn foreign_keys(
    stmt: SQLHSTMT,
    mut pk_catalog: FilterArg,
    mut pk_schema: FilterArg,
    mut pk_table: FilterArg,
    mut fk_catalog: FilterArg,
    mut fk_schema: FilterArg,
    mut fk_table: FilterArg,
) -> SQLRETURN {
    let (pk_catalog_ptr, pk_catalog_len) = pk_catalog.pointer_length();
    let (pk_schema_ptr, pk_schema_len) = pk_schema.pointer_length();
    let (pk_table_ptr, pk_table_len) = pk_table.pointer_length();
    let (fk_catalog_ptr, fk_catalog_len) = fk_catalog.pointer_length();
    let (fk_schema_ptr, fk_schema_len) = fk_schema.pointer_length();
    let (fk_table_ptr, fk_table_len) = fk_table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLForeignKeys(
            stmt,
            pk_catalog_ptr,
            pk_catalog_len,
            pk_schema_ptr,
            pk_schema_len,
            pk_table_ptr,
            pk_table_len,
            fk_catalog_ptr,
            fk_catalog_len,
            fk_schema_ptr,
            fk_schema_len,
            fk_table_ptr,
            fk_table_len,
        )
    }
}

/// The output buffer for a `SQLGetInfo` call: numeric InfoTypes use the C
/// width the type names, character InfoTypes use `BufferLength`, and a null
/// `InfoValuePtr` allocates nothing.
fn info_buffer(info_type: SQLUSMALLINT, buffer_length: SQLSMALLINT, null_value: bool) -> Vec<u8> {
    if null_value {
        return Vec::new();
    }
    let width = match info_type {
        SQL_MAX_CONCURRENT_ACTIVITIES | SQL_MAX_DRIVER_CONNECTIONS => {
            std::mem::size_of::<SQLUSMALLINT>()
        }
        SQL_GETDATA_EXTENSIONS | SQL_STRING_FUNCTIONS | SQL_ASYNC_MODE => {
            std::mem::size_of::<SQLUINTEGER>()
        }
        SQL_DRIVER_HDBC => std::mem::size_of::<SQLULEN>(),
        _ => usize::try_from(buffer_length).unwrap_or(0),
    };
    vec![0u8; width]
}

/// `SQLGetInfo`: the return code, the output bytes, and `StringLengthPtr`.
pub fn get_info(
    dbc: SQLHDBC,
    info_type: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_value: bool,
) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
    let mut buffer = info_buffer(info_type, buffer_length, null_value);
    let pointer = if null_value {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the connection handle is live; the buffer is writable for the
    // InfoType's C width (or null) and the length pointer is valid.
    let return_code = unsafe { SQLGetInfo(dbc, info_type, pointer, buffer_length, &mut length) };
    (return_code, buffer, length)
}

/// The `SQLGetFunctions` output buffer size for a selector.
fn function_buffer(function_id: SQLUSMALLINT) -> Vec<SQLUSMALLINT> {
    let size = match function_id {
        SQL_API_ALL_FUNCTIONS => SQL_API_ALL_FUNCTIONS_SIZE,
        SQL_API_ODBC3_ALL_FUNCTIONS => SQL_API_ODBC3_ALL_FUNCTIONS_SIZE,
        _ => 1,
    };
    vec![0; size]
}

/// `SQLGetFunctions`: the return code and the raw output buffer.
pub fn get_functions(dbc: SQLHDBC, function_id: SQLUSMALLINT) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
    let mut buffer = function_buffer(function_id);
    // SAFETY: the connection handle is live and the buffer is sized for the
    // selector's array (or one element for an individual id).
    let return_code = unsafe { SQLGetFunctions(dbc, function_id, buffer.as_mut_ptr()) };
    (return_code, buffer)
}

/// Decode a character attribute from its ANSI buffer. A null buffer or a
/// failed call yields no text.
fn attribute_text(return_code: SQLRETURN, null_buffer: bool, buffer: &[u8]) -> Option<String> {
    if null_buffer || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    Some(decode_ansi(&buffer[..length]))
}

/// Decode a wide character attribute from its UTF-16LE buffer. A null buffer
/// or a failed call yields no text.
fn attribute_text_wide(
    return_code: SQLRETURN,
    null_buffer: bool,
    buffer: &[u16],
) -> Option<String> {
    if null_buffer || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// `SQLGetData` for ANSI character data.
///
/// Allocates a `buffer_length` byte buffer (at least one byte, so the target
/// pointer stays non-null at length 0), calls the entrypoint, and returns the
/// decoded text and indicator. `SQL_NULL_DATA` yields `None` for the text.
pub fn get_data(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length.max(1)];
    let pointer = buffer.as_mut_ptr().cast();
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement handle is live, the target buffer is writable for
    // `buffer_length`, and the indicator pointer is valid.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            column,
            target_type,
            pointer,
            buffer_length,
            &mut indicator,
        )
    };
    get_data_outcome(return_code, indicator, &buffer)
}

/// The buffer size for a C target: the C type's size for fixed targets, and
/// `buffer_length` bytes for character targets. At least one byte is allocated
/// so a zero-length character target still passes a non-null pointer. The
/// descriptor pseudo types resolve to a C type inside the driver, so they get
/// room for the largest fixed target.
fn target_buffer(target_type: SQLSMALLINT, buffer_length: SQLLEN) -> Vec<u8> {
    // SQL_ARD_TYPE (-99) and SQL_APD_TYPE (-100).
    if matches!(target_type, -99 | -100) {
        return vec![0u8; 64];
    }
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    vec![0u8; size.max(1)]
}

/// `SQLGetData` returning the raw target bytes (library-level).
pub fn get_data_bytes(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
) -> (SQLRETURN, SQLLEN, Vec<u8>) {
    let mut buffer = target_buffer(target_type, buffer_length);
    let pointer = if buffer.is_empty() {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement handle is live, the target buffer is writable for
    // the C target's size, and the indicator pointer is valid.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            column,
            target_type,
            pointer,
            buffer_length,
            &mut indicator,
        )
    };
    // The pseudo types resolve inside the driver, so trim the oversized buffer
    // to the fixed layout the driver reported writing.
    if matches!(target_type, -99 | -100) && indicator > 0 {
        let written = usize::try_from(indicator).unwrap_or(0).min(buffer.len());
        return (return_code, indicator, buffer[..written].to_vec());
    }
    (return_code, indicator, buffer)
}

fn get_data_outcome(
    return_code: SQLRETURN,
    indicator: SQLLEN,
    buffer: &[u8],
) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return (return_code, None, Some(indicator));
    }
    if indicator == SQL_NULL_DATA {
        return (return_code, None, Some(indicator));
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    (
        return_code,
        Some(decode_ansi(&buffer[..length])),
        Some(indicator),
    )
}

/// `SQLFreeStmt`.
pub fn free_stmt(stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFreeStmt(stmt, option) }
}

/// `SQLCloseCursor`.
pub fn close_cursor(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLCloseCursor(stmt) }
}

/// `SQLSetCursorName`.
pub fn set_cursor_name(
    stmt: SQLHSTMT,
    name: Option<&mut [u8]>,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    let pointer = name.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the name buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLSetCursorName(stmt, pointer, name_length) }
}

/// `SQLSetCursorNameW`.
pub fn set_cursor_name_w(
    stmt: SQLHSTMT,
    name: Option<&mut [u16]>,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    let pointer = name.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
    // SAFETY: the statement handle is live and the name buffer (when present)
    // is readable for the supplied unit count or NUL-terminated.
    unsafe { SQLSetCursorNameW(stmt, pointer, name_length) }
}

/// `SQLGetCursorName`: the return code, the decoded name (`None` for a null
/// `CursorName`), and the untruncated `NameLengthPtr` character count.
pub fn get_cursor_name(
    stmt: SQLHSTMT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    get_cursor_name_with(buffer_length, null_name, |pointer, length, name_length| {
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` (or null when requested), and the output pointer is
        // valid.
        unsafe { SQLGetCursorName(stmt, pointer, length, name_length) }
    })
}

/// Run one `SQLGetCursorName` call, allocating `max(BufferLength, 1)` bytes so
/// a zero or negative length still has a pointer, and reading at most
/// `BufferLength - 1` bytes back, stopping at the NUL terminator.
fn get_cursor_name_with(
    buffer_length: SQLSMALLINT,
    null_name: bool,
    call: impl FnOnce(*mut SQLCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u8; allocation];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut name_length: SQLSMALLINT = 0;
    let return_code = call(pointer, buffer_length, &mut name_length);

    let name = if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO)
    {
        None
    } else {
        let capacity = usize::try_from(buffer_length)
            .unwrap_or(0)
            .saturating_sub(1);
        let read = capacity.min(buffer.len());
        let end = buffer[..read]
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(read);
        Some(decode_ansi(&buffer[..end]))
    };
    (return_code, name, name_length)
}

/// `SQLGetCursorNameW`: the return code, the decoded name (`None` for a null
/// `CursorName`), and the untruncated `NameLengthPtr` in SQLWCHAR units.
pub fn get_cursor_name_w(
    stmt: SQLHSTMT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    get_cursor_name_w_with(buffer_length, null_name, |pointer, length, name_length| {
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` units (or null when requested), and the output pointer
        // is valid.
        unsafe { SQLGetCursorNameW(stmt, pointer, length, name_length) }
    })
}

/// Run one `SQLGetCursorNameW` call, allocating `max(BufferLength, 1)`
/// `SQLWCHAR` units so a zero length still has a pointer, and reading at most
/// `min(NameLengthPtr, BufferLength - 1)` units back, stopping at the NUL unit.
fn get_cursor_name_w_with(
    buffer_length: SQLSMALLINT,
    null_name: bool,
    call: impl FnOnce(*mut SQLWCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u16; allocation];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut name_length: SQLSMALLINT = 0;
    let return_code = call(pointer, buffer_length, &mut name_length);

    let name = if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO)
    {
        None
    } else {
        let reported = usize::try_from(name_length).unwrap_or(0);
        let capacity = usize::try_from(buffer_length)
            .unwrap_or(0)
            .saturating_sub(1);
        let read = reported.min(capacity).min(buffer.len());
        let units = &buffer[..read];
        let end = units.iter().position(|unit| *unit == 0).unwrap_or(read);
        Some(String::from_utf16_lossy(&units[..end]))
    };
    (return_code, name, name_length)
}

/// `SQLNativeSql`: the return code, the decoded text that fits in the output
/// buffer (`None` for a null `OutStatementText`), and the untruncated
/// `TextLength2Ptr`.
pub fn native_sql(
    dbc: SQLHDBC,
    text: Option<&mut [u8]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    native_sql_with(
        text,
        text_length,
        buffer_length,
        null_output,
        |input, in_length, output, out_length, text_length_2| {
            // SAFETY: the connection handle is live, the input buffer is
            // readable for `in_length` (or NUL-terminated), the output buffer
            // is writable for `out_length` when non-null, and the length
            // pointer is valid.
            unsafe { SQLNativeSql(dbc, input, in_length, output, out_length, text_length_2) }
        },
    )
}

/// Run one `SQLNativeSql` call, allocating `max(BufferLength, 1)` bytes so a
/// zero or negative length still has a pointer when the output is real, and
/// reading back at most `min(TextLength2Ptr, BufferLength - 1)` bytes.
fn native_sql_with(
    text: Option<&mut [u8]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
    call: impl FnOnce(*mut SQLCHAR, SQLINTEGER, *mut SQLCHAR, SQLINTEGER, *mut SQLINTEGER) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let input = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u8; if null_output { 0 } else { allocation }];
    let output = if null_output {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut reported: SQLINTEGER = 0;
    let return_code = call(input, text_length, output, buffer_length, &mut reported);

    let text =
        if null_output || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
            None
        } else {
            let reported_len = usize::try_from(reported).unwrap_or(0);
            let capacity = usize::try_from(buffer_length)
                .unwrap_or(0)
                .saturating_sub(1);
            let read = reported_len.min(capacity).min(buffer.len());
            let end = buffer[..read]
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(read);
            Some(decode_ansi(&buffer[..end]))
        };
    (return_code, text, reported)
}

/// `SQLNativeSqlW`: the return code, the decoded text that fits in the output
/// buffer (`None` for a null `OutStatementText`), and the untruncated
/// `TextLength2Ptr` in SQLWCHAR units.
pub fn native_sql_w(
    dbc: SQLHDBC,
    text: Option<&mut [u16]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    native_sql_w_with(
        text,
        text_length,
        buffer_length,
        null_output,
        |input, in_length, output, out_length, text_length_2| {
            // SAFETY: the connection handle is live, the input buffer is
            // readable for `in_length` (or NUL-terminated), the output buffer
            // is writable for `out_length` when non-null, and the length
            // pointer is valid.
            unsafe { SQLNativeSqlW(dbc, input, in_length, output, out_length, text_length_2) }
        },
    )
}

/// Run one `SQLNativeSqlW` call, allocating `max(BufferLength, 1)` SQLWCHAR
/// units so a zero or negative length still has a pointer when the output is
/// real, and reading back at most `min(TextLength2Ptr, BufferLength - 1)` units
/// with lossy UTF-16, stopping at the NUL unit.
fn native_sql_w_with(
    text: Option<&mut [u16]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
    call: impl FnOnce(
        *mut SQLWCHAR,
        SQLINTEGER,
        *mut SQLWCHAR,
        SQLINTEGER,
        *mut SQLINTEGER,
    ) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let input = text.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u16; if null_output { 0 } else { allocation }];
    let output = if null_output {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut reported: SQLINTEGER = 0;
    let return_code = call(input, text_length, output, buffer_length, &mut reported);

    let text =
        if null_output || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
            None
        } else {
            let reported_len = usize::try_from(reported).unwrap_or(0);
            let capacity = usize::try_from(buffer_length)
                .unwrap_or(0)
                .saturating_sub(1);
            let read = reported_len.min(capacity).min(buffer.len());
            let units = &buffer[..read];
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(read);
            Some(String::from_utf16_lossy(&units[..end]))
        };
    (return_code, text, reported)
}

pub fn free_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeHandle(handle_type, handle) }
}

pub fn cancel_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLCancelHandle(handle_type, handle) }
}

pub fn cancel(statement: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLCancel(statement) }
}

pub fn complete_async(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    async_ret_code: Option<&mut SQLRETURN>,
) -> SQLRETURN {
    let pointer = async_ret_code.map_or(std::ptr::null_mut(), |code| code as *mut SQLRETURN);
    // SAFETY: the handle is live and the optional output cell is writable.
    unsafe { SQLCompleteAsync(handle_type, handle, pointer) }
}

/// ODBC 2.x entrypoints the driver retains for back-compat. The Driver Manager
/// maps most 2.x calls to the 3.x entrypoints; these wrappers exercise the
/// exports themselves.
pub mod back_compat {
    use super::{
        SQL_SUCCESS, SQLAllocConnect, SQLAllocEnv, SQLFreeConnect, SQLFreeEnv, SQLHDBC, SQLHENV,
        SQLRETURN,
    };

    pub fn alloc_env() -> SQLHENV {
        let mut env: SQLHENV = std::ptr::null_mut();
        // SAFETY: the output pointer is valid.
        let return_code = unsafe { SQLAllocEnv(&mut env) };
        assert_eq!(return_code, SQL_SUCCESS, "SQLAllocEnv failed");
        env
    }

    pub fn alloc_connect(env: SQLHENV) -> SQLHDBC {
        let mut dbc: SQLHDBC = std::ptr::null_mut();
        // SAFETY: the environment handle is live and the output pointer is valid.
        let return_code = unsafe { SQLAllocConnect(env, &mut dbc) };
        assert_eq!(return_code, SQL_SUCCESS, "SQLAllocConnect failed");
        dbc
    }

    pub fn free_connect(dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { SQLFreeConnect(dbc) }
    }

    pub fn free_env(env: SQLHENV) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { SQLFreeEnv(env) }
    }
}

/// First diagnostic record as `SQLSTATE: message` (library-level).
pub fn diagnostics(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; DIAG_MESSAGE_LENGTH];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    // SQL_SUCCESS_WITH_INFO still carries the record; only the message was
    // truncated to the buffer.
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
    }
    // `StringLengthPtr` is the untruncated message length, which can exceed the
    // buffer; only the bytes actually written are decoded.
    let available = (length as usize).min(message.len());
    format!(
        "{}: {}",
        String::from_utf8_lossy(&state[..5]),
        String::from_utf8_lossy(&message[..available])
    )
}

/// `SQLGetDiagRec`: the return code and, when the record exists, its SQLSTATE
/// without the message (library-level).
pub fn get_diag_rec(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    record: SQLSMALLINT,
) -> (SQLRETURN, Option<String>) {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; DIAG_MESSAGE_LENGTH];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
        .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
    (return_code, sql_state)
}

pub fn expect_success(return_code: SQLRETURN, what: &str) {
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{what} returned {return_code} (expected success)"
    );
}

pub fn expect_sqlstate_with(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    expected: &str,
    what: &str,
) {
    let text = driver.diagnostics(handle_type, handle);
    assert!(
        text.starts_with(&format!("{expected}:")),
        "{what}: expected SQLSTATE {expected}, got {text}"
    );
}

pub fn expect_sqlstate(handle_type: SQLSMALLINT, handle: SQLHANDLE, expected: &str, what: &str) {
    expect_sqlstate_with(
        &LibraryDriver::default(),
        handle_type,
        handle,
        expected,
        what,
    );
}

#[cfg(windows)]
pub fn process_exited(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    const WAIT_OBJECT_0: u32 = 0;

    // SAFETY: the pid came from the sidecar's own pid file.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return true;
    }

    // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: `handle` is valid and owned here.
    unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

#[cfg(not(windows))]
pub fn process_exited(_pid: u32) -> bool {
    true
}

// -------------------------------------------------------------------------
// Shared lifecycle scenario
// -------------------------------------------------------------------------

/// Redact a connection string the way the mock's report does: secret values
/// become `***` while keys and separators stay unchanged.
pub(crate) fn redact_connection_string(text: &str) -> String {
    const SECRET_KEYS: [&str; 7] = [
        "PWD",
        "OAuth2ClientSecret",
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "AccessToken",
        "ApiKey",
        "CertificatePassword",
    ];
    fn redact_segment(segment: &str) -> String {
        let Some((key, _)) = segment.split_once('=') else {
            return segment.to_owned();
        };
        let key = key.trim();
        if SECRET_KEYS
            .iter()
            .any(|secret| key.eq_ignore_ascii_case(secret))
        {
            format!("{key}=***")
        } else {
            segment.to_owned()
        }
    }
    let mut out = String::new();
    let mut segment = String::new();
    let mut in_braces = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' if !in_braces => {
                // The host grammar starts a braced value at `{`; a `{` inside
                // braces is a literal character.
                in_braces = true;
                segment.push(character);
            }
            '}' if in_braces && characters.peek() == Some(&'}') => {
                // `}}` inside braces is an escaped literal `}` and does not
                // close the braced value.
                segment.push('}');
                segment.push('}');
                characters.next();
            }
            '}' if in_braces => {
                in_braces = false;
                segment.push(character);
            }
            ';' if !in_braces => {
                out.push_str(&redact_segment(&segment));
                out.push(';');
                segment.clear();
            }
            _ => segment.push(character),
        }
    }
    out.push_str(&redact_segment(&segment));
    out
}

fn connection_string_bytes(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn optional_connection_string(value: Option<&str>) -> Option<Vec<u8>> {
    value.map(connection_string_bytes)
}

/// Exercise the operations every sidecar must implement.
///
/// Allocates an environment (spawning the sidecar), sets the ODBC version,
/// allocates two connections that share the process, connects/disconnects, and
/// frees everything. Sidecar-specific expectations (report file, pid file) are
/// opt-in because the demo samples do not implement them. Mock-shaped
/// assertions apply only when [`Expectations::mock`] is set; a real driver
/// accepts warnings and a completed connection string instead.
pub fn run_ok_path<C: LifecycleConfig>(
    driver: &dyn DriverApi,
    config: &C,
    expectations: Expectations,
) {
    let (alloc_return, env) = driver.alloc_env();
    assert_eq!(
        alloc_return, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    let pid = if expectations.pidfile {
        Some(config.read_pid())
    } else {
        None
    };

    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS,
        "SQLSetEnvAttr failed"
    );

    let (dbc1_return, dbc1) = driver.alloc_connect(env);
    assert_eq!(dbc1_return, SQL_SUCCESS, "SQLAllocHandle(DBC 1) failed");
    let (dbc2_return, dbc2) = driver.alloc_connect(env);
    assert_eq!(dbc2_return, SQL_SUCCESS, "SQLAllocHandle(DBC 2) failed");

    let configured = config.connection_string();
    let parsed = flex_odbc::setup_engine::dsn::ConnectionString::parse_lenient(configured);
    let echoed = configured;
    let reported_line =
        redact_connection_string(&flex_odbc::odbc::auth::wire_connection_string(configured));
    let mut out = vec![0u8; configured.len() + 1];

    let mut input = connection_string_bytes(configured);
    let (first, length) = driver.driver_connect(dbc1, &mut input, &mut out);
    if expectations.mock {
        assert_eq!(
            first,
            SQL_SUCCESS,
            "SQLDriverConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc1)
        );
        assert_eq!(length as usize, echoed.len());
        assert!(
            out[..echoed.len()] == *echoed.as_bytes(),
            "SQLDriverConnect echo mismatch"
        );
    } else {
        assert!(
            first == SQL_SUCCESS || first == SQL_SUCCESS_WITH_INFO,
            "SQLDriverConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc1)
        );
        assert!(
            length > 0,
            "SQLDriverConnect completed connection string is empty"
        );
    }

    let mut input = connection_string_bytes(configured);
    out.fill(0);
    let (second, second_length) = driver.driver_connect(dbc2, &mut input, &mut out);
    if expectations.mock {
        assert_eq!(
            second,
            SQL_SUCCESS,
            "second connection failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert_eq!(second_length as usize, echoed.len());
        assert!(
            out[..echoed.len()] == *echoed.as_bytes(),
            "second SQLDriverConnect echo mismatch"
        );
    } else {
        assert!(
            second == SQL_SUCCESS || second == SQL_SUCCESS_WITH_INFO,
            "second connection failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert!(
            second_length > 0,
            "second SQLDriverConnect completed connection string is empty"
        );
    }

    if expectations.mock && expectations.report {
        let reported = config.reported();
        assert!(
            reported
                .lines()
                .filter(|line| *line == reported_line)
                .count()
                >= 2,
            "the sidecar did not receive both connection strings: {reported:?}"
        );
    }

    if let Some(pid) = pid {
        // Allocating and connecting a second connection must not spawn another
        // sidecar; a new child would overwrite the pid file.
        assert_eq!(
            config.read_pid(),
            pid,
            "a second sidecar was spawned for the same environment"
        );
    }

    // Connecting an already-open connection is an error.
    let mut input = connection_string_bytes(configured);
    let (reconnect, _) = driver.driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(reconnect, SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc1, "08002", "reconnect");

    // An environment with live connections cannot be freed.
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_ENV,
        env,
        "HY010",
        "free env with connections",
    );

    // Disconnecting leaves the sidecar process running.
    expect_success(driver.disconnect(dbc2), "SQLDisconnect");
    if let Some(pid) = pid {
        assert!(
            !process_exited(pid),
            "the sidecar exited on SQLDisconnect; it should live until SQLFreeEnv"
        );
    }
    assert_eq!(driver.disconnect(dbc2), SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "08003", "second disconnect");

    if expectations.mock {
        // A too-small output buffer reports truncation.
        let mut small = [0u8; 8];
        let mut input = connection_string_bytes(configured);
        let (truncated, small_len) = driver.driver_connect(dbc2, &mut input, &mut small);
        if echoed.len() < small.len() {
            assert_eq!(truncated, SQL_SUCCESS);
            assert_eq!(small_len as usize, echoed.len());
            assert!(
                small[..echoed.len()] == *echoed.as_bytes(),
                "SQLDriverConnect small-buffer echo mismatch"
            );
            assert_eq!(small[echoed.len()], 0);
            expect_success(
                driver.disconnect(dbc2),
                "SQLDisconnect after small-buffer connect",
            );
        } else {
            assert_eq!(truncated, SQL_SUCCESS_WITH_INFO);
            assert_eq!(small_len as usize, echoed.len());
            assert!(
                small[..7] == echoed.as_bytes()[..7],
                "SQLDriverConnect truncated echo mismatch"
            );
            assert_eq!(small[7], 0);
            expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "01004", "truncated output");
            expect_success(driver.disconnect(dbc2), "SQLDisconnect after truncation");
        }

        // Non-ASCII values survive the ANSI/UTF-8 boundary.
        let unicode = "DSN=café;";
        let unicode_bytes = encode_ansi(unicode);
        let expected_unicode = decode_ansi(&unicode_bytes);
        let mut unicode_input = unicode_bytes.clone();
        unicode_input.push(0);
        let mut unicode_out = [0u8; 128];
        let (unicode_return, unicode_len) =
            driver.driver_connect(dbc2, &mut unicode_input, &mut unicode_out);
        assert_eq!(
            unicode_return,
            SQL_SUCCESS,
            "non-ASCII connect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert_eq!(unicode_len as usize, unicode_bytes.len());
        assert_eq!(&unicode_out[..unicode_len as usize], &unicode_bytes[..]);
        if expectations.report {
            let reported = config.reported();
            assert!(
                reported.lines().any(|line| line == expected_unicode),
                "the sidecar did not receive the UTF-8 connection string: expected {expected_unicode:?}, got {reported:?}"
            );
        }
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after non-ASCII");
    }

    // SQLConnect builds a connection string and opens through the same path.
    // It uses the configured lifecycle string's DSN/UID/PWD; mock mode keeps
    // the mock/user/secret fallback when no DSN is configured, while a real
    // driver skips the step when there is no DSN.
    let configured_dsn = parsed.get("DSN").filter(|value| !value.is_empty());
    if expectations.mock {
        let mut server = connection_string_bytes(configured_dsn.unwrap_or("mock"));
        let mut user = if configured_dsn.is_some() {
            optional_connection_string(parsed.get("UID"))
        } else {
            Some(b"user\0".to_vec())
        };
        let mut auth = if configured_dsn.is_some() {
            optional_connection_string(parsed.get("PWD"))
        } else {
            Some(b"secret\0".to_vec())
        };
        assert_eq!(
            driver.connect(dbc2, &mut server, user.as_deref_mut(), auth.as_deref_mut()),
            SQL_SUCCESS,
            "SQLConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after SQLConnect");
    } else if let Some(dsn) = configured_dsn {
        let mut server = connection_string_bytes(dsn);
        let mut user = optional_connection_string(parsed.get("UID"));
        let mut auth = optional_connection_string(parsed.get("PWD"));
        let return_code =
            driver.connect(dbc2, &mut server, user.as_deref_mut(), auth.as_deref_mut());
        assert!(
            return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
            "SQLConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after SQLConnect");
    }

    // Empty strings are rejected by the host before sending.
    let mut empty = b"\0".to_vec();
    let (empty_return, _) = driver.driver_connect(dbc2, &mut empty, &mut out);
    assert_eq!(empty_return, SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_DBC,
        dbc2,
        "08001",
        "empty connection string",
    );
    let mut empty_server = b"\0".to_vec();
    assert_eq!(
        driver.connect(dbc2, &mut empty_server, None, None),
        SQL_ERROR
    );
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "IM002", "empty DSN");

    if expectations.mock {
        // SQLDescribeParam reads the prepared statement's markers from the
        // sidecar; the mock and the CSV samples report the same shape.
        let (stmt_return, stmt) = driver.alloc_stmt(dbc1);
        assert_eq!(stmt_return, SQL_SUCCESS, "SQLAllocHandle(STMT) failed");
        let mut text =
            b"select customer_id from customers where customer_id = ? and name = ?\0".to_vec();
        expect_success(
            driver.prepare(stmt, Some(&mut text), SQL_NTS_LEN.into()),
            "SQLPrepare with markers",
        );
        let (return_code, data_type, column_size, decimal_digits, nullable) =
            driver.describe_param(stmt, 1);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "SQLDescribeParam failed: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            (data_type, column_size, decimal_digits, nullable),
            (SQL_VARCHAR, 10, 0, SQL_NULLABLE)
        );
        let (second_return, _, second_size, _, _) = driver.describe_param(stmt, 2);
        assert_eq!(second_return, SQL_SUCCESS);
        assert_eq!(second_size, 20);
        let (past_return, ..) = driver.describe_param(stmt, 3);
        assert_eq!(past_return, SQL_ERROR);
        expect_sqlstate_with(
            driver,
            SQL_HANDLE_STMT,
            stmt,
            "07009",
            "describe past the markers",
        );
        expect_success(
            driver.free_handle(SQL_HANDLE_STMT, stmt),
            "SQLFreeHandle(STMT)",
        );
    }

    // Freeing the last connection and then the environment reaps the child.
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc1),
        "SQLFreeHandle(DBC 1)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc2),
        "SQLFreeHandle(DBC 2)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV)",
    );
    if let Some(pid) = pid {
        // A process that exited after `free_env` is signaled asynchronously: a
        // gRPC peer observes the connection close just before the OS marks the
        // process exited. Wait briefly so the assertion is about termination,
        // not scheduler timing.
        let started = std::time::Instant::now();
        while !process_exited(pid) && started.elapsed() < std::time::Duration::from_millis(200) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            process_exited(pid),
            "sidecar process {pid} is still running after SQLFreeHandle(ENV)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::BoundBuffers;
    use super::parameter_value_bytes;
    use super::parse_sidecar_commands;
    use super::redact_connection_string;
    use crate::SQLHSTMT;
    use crate::convert::types::{
        SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_DOUBLE, SQL_INTEGER,
        SQL_TYPE_TIMESTAMP,
    };
    use crate::parameter_baselines::{ParameterValue, Timestamp};

    fn statement(token: usize) -> SQLHSTMT {
        token as SQLHSTMT
    }

    #[test]
    fn fixed_parameter_values_encode_their_c_type() {
        let (data, indicator) =
            parameter_value_bytes(&ParameterValue::Integer(-2), SQL_C_SLONG, SQL_INTEGER);
        assert_eq!(data, (-2i32).to_le_bytes());
        assert_eq!(indicator, 4);

        let (data, indicator) =
            parameter_value_bytes(&ParameterValue::Double(2.5), SQL_C_DOUBLE, SQL_DOUBLE);
        assert_eq!(data, 2.5f64.to_le_bytes());
        assert_eq!(indicator, 8);

        let timestamp = Timestamp::parse("2023-01-01T00:00:00").expect("timestamp");
        let (data, indicator) = parameter_value_bytes(
            &ParameterValue::Timestamp(timestamp),
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(data.len(), 16);
        assert_eq!(&data[..2], &2023i16.to_le_bytes());
        assert_eq!(&data[2..4], &1u16.to_le_bytes());
        assert_eq!(indicator, 16);
    }

    #[test]
    fn redaction_treats_braced_escapes_and_inner_braces_as_literal() {
        assert_eq!(
            redact_connection_string("Server={a{b}}};PWD=secret;"),
            "Server={a{b}}};PWD=***;"
        );
        assert_eq!(
            redact_connection_string("PWD={a}}b{c};UID=u;"),
            "PWD=***;UID=u;"
        );
    }

    #[test]
    fn mock_lifecycle_accepts_a_short_connection_string() {
        use super::{Expectations, LibraryDriver, SidecarConfig, run_ok_path};

        let name = if cfg!(windows) {
            "flex-odbc-mock-sidecar.exe"
        } else {
            "flex-odbc-mock-sidecar"
        };
        let exe = std::env::current_exe().expect("current test executable");
        let mock = exe
            .ancestors()
            .skip(1)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
            .expect("the mock sidecar binary is built in the cargo target profile directory");

        let mut config = SidecarConfig::new(&mock);
        // Shorter than the 8-byte truncation buffer, so the small-buffer
        // connect returns SQL_SUCCESS with a NUL terminator.
        config.set_connection_string("DSN=a;");
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: true,
            },
        );
    }

    #[test]
    fn sidecar_commands_split_on_newlines() {
        assert_eq!(
            parse_sidecar_commands("first\nsecond\nthird"),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    fn sidecar_commands_drop_blank_lines() {
        assert_eq!(
            parse_sidecar_commands("first\n\n   \n\t\nsecond\n"),
            vec!["first", "second"]
        );
    }

    #[test]
    fn sidecar_commands_trim_surrounding_whitespace() {
        assert_eq!(
            parse_sidecar_commands("  first  \n\tsecond\t"),
            vec!["first", "second"]
        );
    }

    #[test]
    fn sidecar_commands_empty_input_yields_nothing() {
        assert!(parse_sidecar_commands("").is_empty());
        assert!(parse_sidecar_commands("  \n\t\n").is_empty());
    }

    #[test]
    fn sidecar_commands_single_line_yields_one_command() {
        assert_eq!(parse_sidecar_commands("only"), vec!["only"]);
    }

    #[test]
    fn retained_buffers_are_keyed_by_statement_and_column() {
        let buffers = BoundBuffers::default();
        let stmt = statement(1);
        let other = statement(2);

        let mut indicator = vec![0u8; 8];
        indicator.copy_from_slice(&5isize.to_le_bytes());
        buffers.store(stmt, 2, -8, vec![0; 4], 4, None);
        buffers.store(stmt, 1, 1, vec![0; 8], 8, Some(indicator));
        buffers.store(other, 1, 1, vec![0; 8], 8, None);

        // Snapshot reports one statement's columns in ascending order.
        let snapshot = buffers.snapshot(stmt);
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot[0].column, 1);
        assert_eq!(snapshot[0].indicator, Some(5));
        assert_eq!(snapshot[1].column, 2);
        assert_eq!(snapshot[1].indicator, None);

        // A single-column unbind leaves the other column's buffers.
        buffers.remove(stmt, 1);
        assert_eq!(buffers.snapshot(stmt).len(), 1);
        assert_eq!(buffers.snapshot(stmt)[0].column, 2);

        // SQL_UNBIND/SQL_DROP drop every buffer for the statement only.
        buffers.remove_statement(stmt);
        assert!(buffers.snapshot(stmt).is_empty());
        assert_eq!(buffers.snapshot(other).len(), 1);
    }
}
