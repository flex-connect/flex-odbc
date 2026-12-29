use crate::*;
use flex_odbc_test_support::{DriverConfigFixture, EnvGuard};
use std::path::{Path, PathBuf};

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
/// A temporary driver key plus the mock's report/pid files.
pub struct SidecarConfig {
    env: EnvGuard,
    _temp: tempfile::TempDir,
    _config: DriverConfigFixture,
    // The linked SDK reads the in-process seam; the fixture only injects into a
    // separate DLL. Both guards are held for the fixture's lifetime.
    _roots: Option<flex_odbc::ipc::trust_roots::TrustRootsGuard>,
    pub(crate) connection_string: String,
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

#[cfg(test)]
mod tests {
    use super::parse_sidecar_commands;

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
}
