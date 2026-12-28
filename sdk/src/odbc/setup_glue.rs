//! Setup-dialog glue for the ODBC connect path.
//!
//! This module owns the completion-mode plan, the setup-engine prompt, and the
//! production Test/Enumerate adapters. `odbc::connect` re-exports the public
//! adapters and the plan so the FFI entrypoints and the setup crate keep their
//! existing paths.

use crate::odbc::connect::{
    ConnectPlan, alloc_connect, connect, connect_precheck_error_for_location,
    finish_alloc_connect_error, free_test_connection, free_test_environment,
    resolve_connection_location,
};
use crate::odbc::diag::SqlState;
use crate::odbc::error::OdbcError;
use crate::odbc::handles::{self, Connection, EnvId};
use crate::odbc::*;
use std::sync::Arc;

#[cfg(windows)]
use std::collections::BTreeMap;

#[cfg(windows)]
use crate::config::{DriverConfig, select_driver_identifier};
#[cfg(windows)]
use crate::connstr::ConnectionString;
#[cfg(windows)]
use crate::setup_engine::dialog::{
    ConnectionTester, EnumerateRequest, Enumerator, TestOutcome, TestRequest, Win32Dialog,
};
#[cfg(windows)]
use crate::setup_engine::dsn;
#[cfg(windows)]
use crate::setup_engine::engine::{EngineError, Mode, Outcome, RunOptions, SetupEngine};
#[cfg(all(windows, any(test, feature = "test-seams")))]
use crate::setup_engine::engine::{install_scripted_dialog, take_scripted_dialog};
#[cfg(windows)]
use crate::setup_engine::enumerate::{EnumerateLimits, EnumerateOutcome};
#[cfg(windows)]
use crate::setup_engine::registry::{OdbcIni, Scope};
#[cfg(windows)]
use crate::setup_engine::schema;

/// The result of the post-`28000` retry prompt attempt.
pub(in crate::odbc) enum RetryPromptOutcome {
    /// No schema or no `PWD` property: keep the sidecar's `28000` unchanged.
    NotApplicable,
    /// The user confirmed; connect with this prompted string once.
    Completed(String),
    /// The user cancelled the retry prompt.
    Cancelled,
}

/// The `Driver=` value of the named DSN, if the DSN exists.
#[cfg(windows)]
pub(super) fn dsn_driver_identifier(name: &str) -> Option<String> {
    let entry = OdbcIni::from_env().read_dsn(name).ok()??;
    entry.driver().map(str::to_owned)
}

/// No DSN registry exists off Windows.
#[cfg(not(windows))]
pub(super) fn dsn_driver_identifier(_name: &str) -> Option<String> {
    None
}

/// Resolve the completion mode against the setup schema.
///
/// `NOPROMPT` fails `08001` when a schema-required value is missing. `COMPLETE`
/// and `COMPLETE_REQUIRED` prompt only in that case; `PROMPT` always prompts.
/// A prompt is cancelled with `SQL_NO_DATA`. The engine is loaded lazily: a
/// mode that cannot need a prompt does not parse the schema.
#[cfg(windows)]
#[allow(clippy::too_many_lines)]
pub(in crate::odbc) fn plan_connect(
    dbc: &Connection,
    input: &str,
    driver_completion: SQLUSMALLINT,
    window_handle: SQLHWND,
) -> Result<ConnectPlan, OdbcError> {
    let location = resolve_connection_location(input);
    if let Some(error) = connect_precheck_error_for_location(dbc, &location) {
        return Err(error);
    }

    let prompting = driver_completion != SQL_DRIVER_NOPROMPT;
    let Ok(explicit) = ConnectionString::parse(input) else {
        if prompting {
            return Err(OdbcError::new(
                SqlState::UnableToConnect,
                0,
                "The connection string could not be parsed",
            ));
        }
        return Ok(ConnectPlan::Raw);
    };

    let ini = OdbcIni::from_env();
    // An explicit `DRIVER` suppresses the DSN lookup (`OdbcIni::resolve` and
    // the reference's Driver Guidelines): the prompt must not read the DSN
    // entry, pass a DSN to the engine/provider, or use DSN values for prefill.
    // The identity below is then the explicit `DRIVER`, else `flex-odbc`.
    let dsn_name = if explicit.get("DRIVER").is_some() {
        None
    } else {
        explicit
            .dsn_name()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
    };
    let stored = match dsn_name.as_deref() {
        Some(name) => match ini.read_dsn(name) {
            Ok(entry) => entry,
            Err(error) => {
                if prompting {
                    return Err(OdbcError::new(
                        SqlState::UnableToConnect,
                        0,
                        format!("Could not read the data source: {error}"),
                    ));
                }
                None
            }
        },
        None => None,
    };

    let identity = select_driver_identifier(
        explicit.get("DRIVER"),
        stored.as_ref().and_then(|entry| entry.driver()),
    )
    .unwrap_or("flex-odbc");

    let Some(engine) = load_setup_engine(identity).ok() else {
        return if driver_completion == SQL_DRIVER_PROMPT {
            Err(OdbcError::new(
                SqlState::DialogFailed,
                0,
                "Dialog failed: no setup schema is configured",
            ))
        } else {
            Ok(ConnectPlan::Raw)
        };
    };

    let stored_values: Vec<(String, String)> = stored
        .as_ref()
        .map(|entry| {
            entry
                .values()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        })
        .unwrap_or_default();
    let registry_values: BTreeMap<String, String> = stored_values.iter().cloned().collect();
    let explicit_values: BTreeMap<String, String> = explicit
        .iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let prefilled = engine.prefill(Mode::ConnectPrompt, &registry_values, &explicit_values);
    let completed = engine.complete(&prefilled);
    let forwarded = forwarded_connection_string(&explicit, &stored_values);
    let missing_password = needs_missing_password_prompt(
        &engine,
        &explicit,
        &stored_values,
        &explicit_values,
        driver_completion,
    );
    let pwd_without_uid = is_pwd_without_uid_forwarded(&forwarded, driver_completion);
    let missing_uid = if pwd_without_uid {
        schema::user_property(engine.schema()).map(|property| property.key.clone())
    } else {
        None
    };
    if pwd_without_uid && missing_uid.is_none() {
        // Without a declared schema user property the existing inference error
        // is reported by the connect path: no prompt, no IM008, no request.
        return Ok(ConnectPlan::Raw);
    }

    let needs_prompt = match driver_completion {
        SQL_DRIVER_NOPROMPT => {
            if !completed.is_complete() {
                return Err(OdbcError::new(
                    SqlState::UnableToConnect,
                    0,
                    missing_required_message(&completed.missing_required),
                ));
            }
            false
        }
        SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED => {
            !completed.is_complete() || missing_password || missing_uid.is_some()
        }
        SQL_DRIVER_PROMPT => true,
        _ => unreachable!("the completion value was validated by the caller"),
    };
    if !needs_prompt {
        return Ok(ConnectPlan::Raw);
    }

    let required_only = driver_completion == SQL_DRIVER_COMPLETE_REQUIRED;
    let editable_keys = match &missing_uid {
        Some(user_key) => vec![user_key.clone(), "PWD".to_owned()],
        None if missing_password => vec!["PWD".to_owned()],
        None => Vec::new(),
    };
    let outcome = run_prompt(
        &engine,
        &ini,
        dsn_name.as_deref(),
        &explicit_values,
        window_handle,
        required_only,
        &editable_keys,
        &[],
    )
    .map_err(|error| {
        let (state, message) = prompt_error(&error);
        OdbcError::new(state, 0, message)
    })?;

    match outcome {
        Outcome::Connected { values, .. } => {
            let mut prompted = ordered_values(&engine, &values);
            if let Some(user_key) = &missing_uid {
                prompted.retain(|(key, value)| {
                    !(key.eq_ignore_ascii_case(user_key) && blank_value(value))
                });
            }
            let completed_string = dsn::complete_prompted_connection_string(
                &explicit,
                stored_values
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
                &prompted,
            );
            Ok(ConnectPlan::Completed(completed_string))
        }
        Outcome::Cancelled => Ok(ConnectPlan::Cancel),
        Outcome::Invalid { .. } | Outcome::InvalidDsn { .. } | Outcome::DsnNotFound { .. } => {
            Err(OdbcError::new(
                SqlState::UnableToConnect,
                0,
                "The connection values are invalid",
            ))
        }
        Outcome::Saved { .. } | Outcome::Removed { .. } => {
            unreachable!("connect prompt never persists")
        }
    }
}

#[cfg(not(windows))]
pub(in crate::odbc) fn plan_connect(
    _dbc: &Connection,
    _input: &str,
    _driver_completion: SQLUSMALLINT,
    _window_handle: SQLHWND,
) -> Result<ConnectPlan, OdbcError> {
    Ok(ConnectPlan::Raw)
}

/// Decide whether the COMPLETE/COMPLETE_REQUIRED missing-password rule prompts.
#[cfg(windows)]
fn needs_missing_password_prompt(
    engine: &SetupEngine,
    explicit: &ConnectionString,
    stored_values: &[(String, String)],
    explicit_values: &BTreeMap<String, String>,
    driver_completion: SQLUSMALLINT,
) -> bool {
    if !matches!(
        driver_completion,
        SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED
    ) {
        return false;
    }
    if schema::password_property(engine.schema()).is_none() {
        return false;
    }

    // Raw merged values: defaults, stored DSN values, then explicit keywords,
    // including undeclared keywords.
    let mut merged = engine.prefill(Mode::ConnectPrompt, &BTreeMap::new(), &BTreeMap::new());
    for (key, value) in stored_values {
        overlay_raw_value(&mut merged, key, value);
    }
    for (key, value) in explicit_values {
        overlay_raw_value(&mut merged, key, value);
    }
    let user_supplied = raw_lookup(&merged, "UID").is_some_and(|value| !blank_value(value));
    let password_missing = raw_lookup(&merged, "PWD").is_none_or(blank_value);
    if !user_supplied || !password_missing {
        return false;
    }

    // The family is inferred from the merged connection string the connect
    // path forwards: resolved DSN + explicit (explicit-only when an explicit
    // DRIVER suppresses the DSN), never schema defaults.
    let forwarded = forwarded_connection_string(explicit, stored_values);
    let Ok(parsed) = ConnectionString::parse(&forwarded) else {
        return false;
    };
    matches!(
        crate::odbc::auth::infer_family(&parsed),
        Ok(crate::odbc::auth::Family::Basic
            | crate::odbc::auth::Family::UidOnly
            | crate::odbc::auth::Family::Anonymous)
    )
}

/// The merged connection string the connect path forwards: resolved DSN plus
/// explicit keywords (explicit-only when an explicit DRIVER suppresses the DSN),
/// never schema defaults.
#[cfg(windows)]
fn forwarded_connection_string(
    explicit: &ConnectionString,
    stored_values: &[(String, String)],
) -> String {
    dsn::complete_connection_string(
        explicit,
        stored_values
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    )
}

/// Whether the forwarded string hits the COMPLETE/COMPLETE_REQUIRED
/// PWD-without-UID inference error.
#[cfg(windows)]
fn is_pwd_without_uid_forwarded(forwarded: &str, driver_completion: SQLUSMALLINT) -> bool {
    if !matches!(
        driver_completion,
        SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED
    ) {
        return false;
    }
    let Ok(parsed) = ConnectionString::parse(forwarded) else {
        return false;
    };
    match crate::odbc::auth::infer_family(&parsed) {
        Err(error) => crate::odbc::auth::is_pwd_without_uid_error(&error),
        Ok(_) => false,
    }
}

#[cfg(windows)]
fn overlay_raw_value(values: &mut BTreeMap<String, String>, key: &str, value: &str) {
    values.retain(|existing, _| !existing.eq_ignore_ascii_case(key));
    values.insert(key.to_owned(), value.to_owned());
}

#[cfg(windows)]
fn raw_lookup<'a>(values: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.as_str())
}

#[cfg(windows)]
fn blank_value(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t'))
}

/// Re-prompt once after a sidecar `28000` connect rejection.
///
/// The schema is checked before the failed attempt's diagnostics are cleared:
/// with no configured schema or no `PWD` property the original `28000` stays
/// and the outcome is [`RetryPromptOutcome::NotApplicable`].
#[cfg(windows)]
pub(in crate::odbc) fn retry_prompt(
    dbc: &Connection,
    input: &str,
    driver_completion: SQLUSMALLINT,
    window_handle: SQLHWND,
) -> Result<RetryPromptOutcome, OdbcError> {
    let explicit = ConnectionString::parse(input).map_err(|_| {
        OdbcError::new(
            SqlState::UnableToConnect,
            0,
            "The connection string could not be parsed",
        )
    })?;
    let ini = OdbcIni::from_env();
    let dsn_name = if explicit.get("DRIVER").is_some() {
        None
    } else {
        explicit
            .dsn_name()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
    };
    let stored = match dsn_name.as_deref() {
        Some(name) => match ini.read_dsn(name) {
            Ok(entry) => entry,
            Err(error) => {
                return Err(OdbcError::new(
                    SqlState::UnableToConnect,
                    0,
                    format!("Could not read the data source: {error}"),
                ));
            }
        },
        None => None,
    };
    let identity = select_driver_identifier(
        explicit.get("DRIVER"),
        stored.as_ref().and_then(|entry| entry.driver()),
    )
    .unwrap_or("flex-odbc");
    let engine = match load_setup_engine(identity) {
        Ok(engine) => engine,
        Err(EngineError::MissingSchema) => return Ok(RetryPromptOutcome::NotApplicable),
        Err(error) => {
            let (state, message) = prompt_error(&error);
            return Err(OdbcError::new(state, 0, message));
        }
    };
    if schema::password_property(engine.schema()).is_none() {
        return Ok(RetryPromptOutcome::NotApplicable);
    }

    let stored_values: Vec<(String, String)> = stored
        .as_ref()
        .map(|entry| {
            entry
                .values()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        })
        .unwrap_or_default();
    let explicit_values: BTreeMap<String, String> = explicit
        .iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let user_key = engine
        .schema()
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .find(|property| property.key.eq_ignore_ascii_case("UID"))
        .map(|property| property.key.clone())
        .unwrap_or_else(|| "UID".to_owned());
    let editable_keys = vec!["PWD".to_owned(), user_key];
    let clear_keys = vec!["PWD".to_owned()];
    let required_only = driver_completion == SQL_DRIVER_COMPLETE_REQUIRED;

    dbc.diags().clear();
    let outcome = run_prompt(
        &engine,
        &ini,
        dsn_name.as_deref(),
        &explicit_values,
        window_handle,
        required_only,
        &editable_keys,
        &clear_keys,
    )
    .map_err(|error| {
        let (state, message) = prompt_error(&error);
        OdbcError::new(state, 0, message)
    })?;

    match outcome {
        Outcome::Connected { values, .. } => {
            let prompted = ordered_values(&engine, &values);
            let completed_string = dsn::complete_prompted_connection_string_cleared(
                &explicit,
                stored_values
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
                &prompted,
                &["PWD"],
            );
            Ok(RetryPromptOutcome::Completed(completed_string))
        }
        Outcome::Cancelled => Ok(RetryPromptOutcome::Cancelled),
        Outcome::Invalid { .. } | Outcome::InvalidDsn { .. } | Outcome::DsnNotFound { .. } => {
            Err(OdbcError::new(
                SqlState::UnableToConnect,
                0,
                "The connection values are invalid",
            ))
        }
        Outcome::Saved { .. } | Outcome::Removed { .. } => {
            unreachable!("connect prompt never persists")
        }
    }
}

#[cfg(not(windows))]
pub(in crate::odbc) fn retry_prompt(
    _dbc: &Connection,
    _input: &str,
    _driver_completion: SQLUSMALLINT,
    _window_handle: SQLHWND,
) -> Result<RetryPromptOutcome, OdbcError> {
    Ok(RetryPromptOutcome::NotApplicable)
}

/// Resolve the application's `DSN` keyword against ODBC.INI.
///
/// Returns the canonical completed connection string when a data source
/// section resolves, or `None` when the input carries an explicit `DRIVER`, has
/// no usable `DSN`, names an unregistered data source, or the registry cannot
/// be read. `None` means the shared connect path forwards and echoes the input
/// unchanged. Resolution is the setup parser plus the registry only; it never
/// reads the setup schema.
#[cfg(windows)]
pub(super) fn resolved_connection_string(connection_string: &str) -> Option<String> {
    crate::setup_engine::registry::OdbcIni::from_env().resolve(connection_string)
}

#[cfg(not(windows))]
pub(super) fn resolved_connection_string(_connection_string: &str) -> Option<String> {
    None
}

/// Run the shared setup engine in `Mode::ConnectPrompt`.
///
/// A configured provider takes precedence inside the engine. Without one, the
/// installed scripted dialog (a test seam) or the built-in Win32 dialog
/// parented to `window_handle` runs.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_prompt(
    engine: &SetupEngine,
    ini: &OdbcIni,
    dsn: Option<&str>,
    explicit: &BTreeMap<String, String>,
    window_handle: SQLHWND,
    required_only: bool,
    editable_keys: &[String],
    clear_keys: &[String],
) -> Result<Outcome, EngineError> {
    let mut options = RunOptions::new(Mode::ConnectPrompt, Scope::User);
    options.dsn = dsn.map(str::to_owned);
    options.explicit = explicit.clone();
    options.hwnd = Some((window_handle as usize).to_string());
    options.required_only = required_only;
    options.editable_keys = editable_keys.to_vec();
    options.clear_keys = clear_keys.to_vec();

    #[cfg(any(test, feature = "test-seams"))]
    {
        if let Some(mut dialog) = take_scripted_dialog() {
            let mut enumerator = HostEnumerator::new();
            let outcome =
                engine.run_with_enumerator(ini, &options, Some(&mut dialog), &mut enumerator);
            install_scripted_dialog(dialog);
            return outcome;
        }
    }
    let mut dialog = Win32Dialog::new(
        window_handle as isize,
        Box::new(HostConnectionTester::new()),
        Box::new(HostEnumerator::new()),
    );
    let mut enumerator = HostEnumerator::new();
    engine.run_with_enumerator(ini, &options, Some(&mut dialog), &mut enumerator)
}

/// Load the setup engine for a driver identity, or `MissingSchema` when the
/// configuration cannot supply one.
#[cfg(windows)]
fn load_setup_engine(identity: &str) -> Result<SetupEngine, EngineError> {
    let loaded =
        DriverConfig::load_for_driver(Some(identity)).map_err(|_| EngineError::MissingSchema)?;
    SetupEngine::from_config(identity, &loaded.config)
}

/// Every declared value in schema document order.
#[cfg(windows)]
fn ordered_values(
    engine: &SetupEngine,
    values: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    engine
        .schema()
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .filter_map(|property| {
            values
                .get(&property.key)
                .map(|value| (property.key.clone(), value.clone()))
        })
        .collect()
}

/// Map an engine failure to its connect-prompt SQLSTATE.
#[cfg(windows)]
fn prompt_error(error: &EngineError) -> (SqlState, String) {
    match error {
        EngineError::Provider(_) => (SqlState::DialogFailed, format!("Dialog failed: {error}")),
        EngineError::ProviderInvalid { .. } | EngineError::Registry(_) => {
            (SqlState::UnableToConnect, format!("{error}"))
        }
        EngineError::MissingSchema
        | EngineError::SchemaNotAbsolute { .. }
        | EngineError::SchemaIo { .. }
        | EngineError::Schema(_)
        | EngineError::EmptyDriver => (SqlState::DialogFailed, format!("Dialog failed: {error}")),
    }
}

/// The `08001` message naming the schema-required keys in document order.
fn missing_required_message(keys: &[String]) -> String {
    format!("Missing required connection values: {}", keys.join(", "))
}

// -------------------------------------------------------------------------
// Setup dialog Test
// -------------------------------------------------------------------------

/// The production [`ConnectionTester`]: one in-process environment ->
/// connect (`SQL_DRIVER_NOPROMPT`) -> free.
///
/// It uses the host's own allocation and connect helpers, imports no
/// `odbc32`, adds no export, and never invokes the setup provider. The DBC is
/// freed before the ENV on every path, including a discovery, spawn, or connect
/// failure, so the sidecar is always reaped.
#[cfg(windows)]
pub struct HostConnectionTester;

#[cfg(windows)]
impl HostConnectionTester {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl Default for HostConnectionTester {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl ConnectionTester for HostConnectionTester {
    fn test(&mut self, request: &TestRequest) -> TestOutcome {
        let connection_string = test_connection_string(request);
        let (env_id, env) = handles::alloc_env_object();
        if let Err(error) = env.establish_sidecar() {
            free_test_environment(&env);
            return test_failed(None, error.to_string());
        }

        match allocate_test_connection(env_id, &env) {
            Ok(dbc) => {
                let outcome = connect_test_connection(&dbc, &connection_string);
                free_test_connection(&dbc, &env);
                outcome
            }
            Err(outcome) => {
                free_test_environment(&env);
                outcome
            }
        }
    }
}

/// The production [`Enumerator`]: resolve the driver configuration, then run
/// one setup-engine enumeration probe.
///
/// The probe owns its transient environment and connection; this adapter holds
/// no capability cache and adds no export, handle, or transport.
#[cfg(windows)]
pub struct HostEnumerator;

#[cfg(windows)]
impl HostEnumerator {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl Default for HostEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl Enumerator for HostEnumerator {
    fn enumerate(&mut self, request: &EnumerateRequest) -> EnumerateOutcome {
        match DriverConfig::load_for_driver(Some(&request.driver)) {
            Ok(loaded) => crate::odbc::enumerate::enumerate_for_driver(
                &request.driver,
                &loaded.config,
                &request.values,
                request.scope,
                EnumerateLimits::default(),
            ),
            Err(error) => EnumerateOutcome::Failed {
                sql_state: Some(error.sql_state().to_owned()),
                message: error.to_string(),
            },
        }
    }
}

/// Render the Test request as a connection string with the canonical quoting
/// rule; secrets are included because the test never persists the string.
#[cfg(windows)]
fn test_connection_string(request: &TestRequest) -> String {
    let mut connection_string = String::new();
    if !request.driver.is_empty() {
        connection_string.push_str("DRIVER=");
        connection_string.push_str(&dsn::quote_value(&request.driver));
        connection_string.push(';');
    }
    if let Some(dsn) = &request.dsn {
        connection_string.push_str("DSN=");
        connection_string.push_str(&dsn::quote_value(dsn));
        connection_string.push(';');
    }
    for (key, value) in &request.values {
        connection_string.push_str(key);
        connection_string.push('=');
        connection_string.push_str(&dsn::quote_value(value));
        connection_string.push(';');
    }
    connection_string
}

/// Allocate the test connection through the shared `SQLAllocHandle(DBC)` path.
#[cfg(windows)]
fn allocate_test_connection(
    env_id: EnvId,
    env: &handles::Environment,
) -> Result<Arc<Connection>, TestOutcome> {
    alloc_connect(env_id, env)
        .map(|allocated| allocated.dbc)
        .map_err(|error| {
            let _ = finish_alloc_connect_error(env, error);
            test_outcome_from_diagnostics(env.diags())
        })
}

#[cfg(windows)]
fn connect_test_connection(dbc: &Connection, connection_string: &str) -> TestOutcome {
    // Never prompt: the dialog already validated the current values, so a
    // NOPROMPT completion check distinguishes a schema failure from the live
    // connection result.
    let forwarded = match plan_connect(
        dbc,
        connection_string,
        SQL_DRIVER_NOPROMPT,
        std::ptr::null_mut(),
    ) {
        Ok(ConnectPlan::Raw) => connection_string.to_owned(),
        Ok(ConnectPlan::Completed(completed)) => completed,
        Ok(ConnectPlan::Cancel) => {
            return test_failed(None, "the connection test was canceled");
        }
        Err(error) => {
            dbc.diags()
                .set(error.state, error.native, error.message.as_ref());
            return test_outcome_from_diagnostics(dbc.diags());
        }
    };
    let (return_code, _) = connect(dbc, &forwarded, false);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        return TestOutcome::Success;
    }
    test_outcome_from_diagnostics(dbc.diags())
}

#[cfg(windows)]
fn test_outcome_from_diagnostics(diags: &crate::odbc::diag::DiagSink) -> TestOutcome {
    match diags.records().into_iter().next() {
        Some(record) => TestOutcome::Failed {
            sql_state: Some(record.state_str().to_owned()),
            message: record.message,
        },
        None => test_failed(None, "the connection test failed"),
    }
}

#[cfg(windows)]
fn test_failed(sql_state: Option<&str>, message: impl Into<String>) -> TestOutcome {
    TestOutcome::Failed {
        sql_state: sql_state.map(str::to_owned),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::handles::DbcId;

    #[cfg(windows)]
    use std::ffi::OsString;
    #[cfg(windows)]
    use std::path::{Path, PathBuf};
    #[cfg(windows)]
    use std::sync::{Arc, Mutex};

    #[cfg(windows)]
    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    #[cfg(windows)]
    use flex_odbc_proto::tonic::codegen::async_trait;
    #[cfg(windows)]
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    #[cfg(windows)]
    use flex_odbc_proto::{
        EnumerateResponse, HelloResponse, OperationResponse, Request, Response, request, response,
    };

    #[cfg(windows)]
    use crate::config::test_support::TestDriverKey;
    #[cfg(windows)]
    use crate::config::{
        REGISTRY_PROTOCOL_TYPE, REGISTRY_SETUP_SCHEMA, REGISTRY_TRANSPORT_ENDPOINT,
        REGISTRY_TRANSPORT_TLS_SERVER_NAME, REGISTRY_TRANSPORT_TOKEN_FILE,
    };
    #[cfg(windows)]
    use crate::ipc::PROTOCOL_VERSION;
    #[cfg(windows)]
    use crate::ipc::grpc::test_support::TestServer;
    #[cfg(windows)]
    use crate::ipc::trust_roots::TrustRootsGuard;
    #[cfg(windows)]
    use crate::platform::registry as platform_registry;
    #[cfg(windows)]
    use crate::setup_engine::engine::{
        DialogOutcome, ScriptedDialog, install_scripted_dialog, take_scripted_dialog,
    };
    #[cfg(windows)]
    use crate::setup_engine::enumerate::EnumerateScope;
    #[cfg(windows)]
    use crate::setup_engine::registry::ODBCINI_ROOT_ENV;
    #[cfg(windows)]
    use crate::sync::MutexExt;
    #[cfg(windows)]
    use crate::test_certs::TlsIdentity;

    #[cfg(windows)]
    const DEFAULT_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "Connection",
        "properties": [
          {"key": "Beta", "label": "Beta", "type": "string", "required": true}
        ]
      }]
    }"#;

    #[cfg(windows)]
    const ALT_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "Connection",
        "properties": [
          {"key": "Alpha", "label": "Alpha", "type": "string", "required": true}
        ]
      }]
    }"#;

    #[cfg(windows)]
    fn test_request(driver: &str, dsn: Option<&str>) -> TestRequest {
        let mut values = BTreeMap::new();
        values.insert("Server".to_owned(), "db".to_owned());
        TestRequest {
            mode: Mode::Add,
            driver: driver.to_owned(),
            dsn: dsn.map(str::to_owned),
            values,
            secret_keys: Vec::new(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn test_connection_string_prepends_the_quoted_driver() {
        let text = test_connection_string(&test_request("flex odbc;test", Some("Sales")));
        assert_eq!(
            text, "DRIVER={flex odbc;test};DSN=Sales;Server=db;",
            "{text}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn test_connection_string_carries_the_driver_for_an_unsaved_dsn() {
        let text = test_connection_string(&test_request("flex-odbc", None));
        assert_eq!(text, "DRIVER=flex-odbc;Server=db;", "{text}");
    }

    #[cfg(windows)]
    #[test]
    fn test_connection_string_omits_an_empty_driver() {
        let text = test_connection_string(&test_request("", None));
        assert_eq!(text, "Server=db;", "{text}");
    }

    #[cfg(windows)]
    #[test]
    fn test_connection_string_includes_driver_request_driver() {
        let text = test_connection_string(&test_request("flex-odbc-alt", None));
        assert!(text.contains("DRIVER=flex-odbc-alt;"), "{text}");
        assert!(!text.contains("DRIVER=flex-odbc;"), "{text}");
    }

    #[cfg(windows)]
    struct IniRoot {
        path: String,
        previous: Option<OsString>,
    }

    #[cfg(windows)]
    impl IniRoot {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = format!(
                r"SOFTWARE\FlexOdbcTests\setup-glue-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(ODBCINI_ROOT_ENV, &path) };
            Self { path, previous }
        }
    }

    #[cfg(windows)]
    impl Drop for IniRoot {
        fn drop(&mut self) {
            platform_registry::delete(platform_registry::Root::CurrentUser, &self.path)
                .unwrap_or(());
            // SAFETY: as in `new`.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
        }
    }

    #[cfg(windows)]
    #[derive(Default)]
    struct ProbeState {
        hellos: usize,
        alloc_envs: usize,
        alloc_connects: usize,
        connects: Vec<(u64, String)>,
        enumerates: usize,
        next_connection_id: u64,
    }

    #[cfg(windows)]
    struct ProbeServer {
        state: Arc<Mutex<ProbeState>>,
    }

    #[cfg(windows)]
    fn operation_success(connection_id: u64) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: true,
            connection_id,
            ..Default::default()
        })
    }

    #[cfg(windows)]
    #[async_trait]
    impl SidecarService for ProbeServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let mut request = request.into_inner();
            let request_id = request.request_id;
            let body = {
                let mut state = self.state.lock_recover();
                match request.body.take() {
                    Some(request::Body::Hello(_)) => {
                        state.hellos += 1;
                        response::Body::Hello(HelloResponse {
                            version: PROTOCOL_VERSION,
                            implementation: "setup-glue-test".to_owned(),
                            supports_enumeration: true,
                            ..Default::default()
                        })
                    }
                    Some(request::Body::AllocEnv(_)) => {
                        state.alloc_envs += 1;
                        operation_success(1)
                    }
                    Some(request::Body::AllocConnect(_)) => {
                        let connection_id = state.next_connection_id;
                        state.next_connection_id += 1;
                        state.alloc_connects += 1;
                        operation_success(connection_id)
                    }
                    Some(request::Body::Connect(connect)) => {
                        state
                            .connects
                            .push((connect.connection_id, connect.connection_string.clone()));
                        operation_success(connect.connection_id)
                    }
                    Some(request::Body::Enumerate(_)) => {
                        state.enumerates += 1;
                        response::Body::Enumerate(EnumerateResponse {
                            supported: true,
                            success: true,
                            names: vec!["db1".to_owned()],
                            ..Default::default()
                        })
                    }
                    Some(request::Body::Disconnect(disconnect)) => {
                        operation_success(disconnect.connection_id)
                    }
                    Some(request::Body::FreeConnect(free)) => operation_success(free.connection_id),
                    Some(request::Body::FreeEnv(_)) => operation_success(1),
                    Some(request::Body::SetAttribute(_)) => {
                        response::Body::Attribute(flex_odbc_proto::AttributeResponse {
                            success: true,
                            ..Default::default()
                        })
                    }
                    _ => operation_success(1),
                }
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    #[cfg(windows)]
    trait WriteValue {
        fn write_value(&self, name: &str, value: &str);
    }

    #[cfg(windows)]
    impl WriteValue for TestDriverKey {
        fn write_value(&self, name: &str, value: &str) {
            self.set(name, value);
        }
    }

    #[cfg(windows)]
    impl WriteValue for platform_registry::Key {
        fn write_value(&self, name: &str, value: &str) {
            platform_registry::write_string(self, name, value).expect("write registry value");
        }
    }

    #[cfg(windows)]
    fn write_connection_values(key: &impl WriteValue, endpoint: &str, token: &Path) {
        key.write_value(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.write_value(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
        key.write_value(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        key.write_value(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost");
    }

    #[cfg(windows)]
    struct Fixture {
        _key: TestDriverKey,
        _ini: IniRoot,
        _identity: TlsIdentity,
        _roots: TrustRootsGuard,
        _temp: tempfile::TempDir,
        _server: TestServer,
        state: Arc<Mutex<ProbeState>>,
        _token: PathBuf,
    }

    #[cfg(windows)]
    impl Fixture {
        fn new(host_only_default: bool) -> Self {
            let identity = TlsIdentity::generate();
            let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                .expect("install the test trust roots");
            let temp = tempfile::tempdir().expect("tempdir");
            let token = temp.path().join("token");
            std::fs::write(&token, b"session-token\n").expect("write token");
            let ini = IniRoot::new();
            let key = TestDriverKey::new();
            let state = Arc::new(Mutex::new(ProbeState {
                next_connection_id: 100,
                ..Default::default()
            }));
            let server = TestServer::start_tls(
                ProbeServer {
                    state: Arc::clone(&state),
                },
                &identity,
                false,
            );
            let default_schema = temp.path().join("default-schema.json");
            std::fs::write(&default_schema, DEFAULT_SCHEMA).expect("write default schema");
            let alt_schema = temp.path().join("alt-schema.json");
            std::fs::write(&alt_schema, ALT_SCHEMA).expect("write alt schema");
            if !host_only_default {
                write_connection_values(&key, server.endpoint(), &token);
                key.write_value(REGISTRY_SETUP_SCHEMA, &default_schema.display().to_string());
            }
            let alt = key.create_subkey("flex-odbc-alt");
            write_connection_values(&alt, server.endpoint(), &token);
            alt.write_value(REGISTRY_SETUP_SCHEMA, &alt_schema.display().to_string());
            Self {
                _key: key,
                _ini: ini,
                _identity: identity,
                _roots: roots,
                _temp: temp,
                _server: server,
                state,
                _token: token,
            }
        }

        fn write_dsn(&self, name: &str, driver: &str, values: &BTreeMap<String, String>) {
            OdbcIni::from_env()
                .write_dsn(Scope::User, name, driver, values)
                .expect("write DSN");
        }

        fn open(&self) -> (EnvId, DbcId, Arc<Connection>) {
            let env_id = handles::alloc_env();
            let env = handles::get_env(env_id).expect("environment");
            env.establish_sidecar().expect("establish environment");
            let allocated = match alloc_connect(env_id, &env) {
                Ok(allocated) => allocated,
                Err(_) => panic!("allocate connection"),
            };
            let dbc_id = allocated.id;
            let dbc = handles::get_dbc(dbc_id).expect("connection object");
            (env_id, dbc_id, dbc)
        }

        fn close(&self, env_id: EnvId, dbc_id: DbcId) {
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
                SQL_SUCCESS
            );
        }
    }

    #[cfg(windows)]
    fn plan_error(result: Result<ConnectPlan, OdbcError>) -> OdbcError {
        match result {
            Ok(_) => panic!("expected a connect plan error"),
            Err(error) => error,
        }
    }

    #[cfg(windows)]
    #[test]
    fn plan_connect_selects_the_driver_identity_from_explicit_driver_or_dsn() {
        let fixture = Fixture::new(false);
        let (env_id, dbc_id, dbc) = fixture.open();
        fixture.write_dsn("Sales", "flex-odbc-alt", &BTreeMap::new());
        fixture.write_dsn("DefaultDsn", "flex-odbc", &BTreeMap::new());

        let error = plan_error(plan_connect(
            &dbc,
            "DRIVER=flex-odbc-alt;Server=db",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        ));
        assert!(error.message.contains("Alpha"), "{}", error.message);
        assert!(!error.message.contains("Beta"), "{}", error.message);

        let error = plan_error(plan_connect(
            &dbc,
            "DSN=DefaultDsn;DRIVER=flex-odbc-alt;Server=db",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        ));
        assert!(error.message.contains("Alpha"), "{}", error.message);

        let error = plan_error(plan_connect(
            &dbc,
            "DSN=Sales",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        ));
        assert!(error.message.contains("Alpha"), "{}", error.message);

        let error = plan_error(plan_connect(
            &dbc,
            "Server=db",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        ));
        assert!(error.message.contains("Beta"), "{}", error.message);
        assert!(!error.message.contains("Alpha"), "{}", error.message);

        fixture.close(env_id, dbc_id);
    }

    #[cfg(windows)]
    #[test]
    fn plan_connect_completed_string_carries_driver_when_the_dsn_or_app_supplies_one() {
        let fixture = Fixture::new(false);
        let (env_id, dbc_id, dbc) = fixture.open();
        let mut values = BTreeMap::new();
        values.insert("Alpha".to_owned(), "x".to_owned());

        install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
            dsn: None,
            values: values.clone(),
        }]));
        let plan = plan_connect(
            &dbc,
            "DRIVER=flex-odbc-alt",
            SQL_DRIVER_PROMPT,
            std::ptr::null_mut(),
        )
        .expect("connect plan");
        let ConnectPlan::Completed(text) = plan else {
            panic!("expected a completed connection string");
        };
        assert!(text.contains("DRIVER=flex-odbc-alt"), "{text}");

        fixture.write_dsn("Sales", "flex-odbc-alt", &BTreeMap::new());
        install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
            dsn: None,
            values,
        }]));
        let plan = plan_connect(&dbc, "DSN=Sales", SQL_DRIVER_PROMPT, std::ptr::null_mut())
            .expect("connect plan");
        let ConnectPlan::Completed(text) = plan else {
            panic!("expected a completed connection string");
        };
        assert!(text.contains("DRIVER=flex-odbc-alt"), "{text}");

        let _ = take_scripted_dialog();
        fixture.close(env_id, dbc_id);
    }

    #[cfg(windows)]
    #[test]
    fn plan_connect_completed_string_omits_driver_when_neither_supplies_one() {
        let fixture = Fixture::new(false);
        let (env_id, dbc_id, dbc) = fixture.open();
        let mut values = BTreeMap::new();
        values.insert("Beta".to_owned(), "y".to_owned());
        install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
            dsn: None,
            values,
        }]));
        let plan = plan_connect(&dbc, "Server=db", SQL_DRIVER_PROMPT, std::ptr::null_mut())
            .expect("connect plan");
        let ConnectPlan::Completed(text) = plan else {
            panic!("expected a completed connection string");
        };
        assert!(!text.to_ascii_uppercase().contains("DRIVER="), "{text}");
        assert!(resolve_connection_location(&text).is_default(), "{text}");

        let _ = take_scripted_dialog();
        fixture.close(env_id, dbc_id);
    }

    #[cfg(windows)]
    #[test]
    fn enumerator_probe_binds_to_the_loaded_driver_key() {
        let fixture = Fixture::new(false);
        let mut enumerator = HostEnumerator::new();
        let outcome = enumerator.enumerate(&EnumerateRequest {
            driver: "flex-odbc-alt".to_owned(),
            values: BTreeMap::from([("Server".to_owned(), "db".to_owned())]),
            secret_keys: Vec::new(),
            scope: EnumerateScope::Databases,
        });
        match outcome {
            EnumerateOutcome::Enumerated { names, truncated } => {
                assert_eq!(names, vec!["db1".to_owned()]);
                assert!(!truncated);
            }
            _ => panic!("expected an enumerated outcome"),
        }
        let state = fixture.state.lock_recover();
        assert_eq!(state.hellos, 1, "one session handshake");
        assert_eq!(state.alloc_envs, 1, "one session alloc_env");
        assert_eq!(state.alloc_connects, 1);
        assert_eq!(state.connects.len(), 1);
        assert!(
            state.connects[0].1.contains("DRIVER=flex-odbc-alt"),
            "{:?}",
            state.connects
        );
        assert_eq!(state.enumerates, 1);
    }

    #[cfg(windows)]
    #[test]
    fn plan_connect_precheck_runs_after_driver_key_resolution() {
        let fixture = Fixture::new(true);
        let (env_id, dbc_id, dbc) = fixture.open();

        let error = plan_error(plan_connect(
            &dbc,
            "Server=db",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        ));
        assert_eq!(error.state.as_str(), "IM002", "{}", error.message);

        let plan = plan_connect(
            &dbc,
            "DRIVER=flex-odbc-alt;Alpha=x;Server=db",
            SQL_DRIVER_NOPROMPT,
            std::ptr::null_mut(),
        );
        match plan {
            Ok(ConnectPlan::Raw) => {}
            Ok(_) => panic!("expected a raw plan for the second key"),
            Err(error) => panic!(
                "second key precheck failed: {} {}",
                error.state.as_str(),
                error.message
            ),
        }

        fixture.close(env_id, dbc_id);
    }
}
