use std::collections::BTreeMap;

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
