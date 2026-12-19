//! Setup-dialog glue for the ODBC connect path.
//!
//! This module owns the completion-mode plan, the setup-engine prompt, and the
//! production Test/Enumerate adapters. `odbc::connect` re-exports the public
//! adapters and the plan so the FFI entrypoints and the setup crate keep their
//! existing paths.

use crate::odbc::connect::{
    ConnectPlan, alloc_connect, connect, connect_precheck_error, finish_alloc_connect_error,
    free_test_connection, free_test_environment,
};
use crate::odbc::diag::SqlState;
use crate::odbc::error::OdbcError;
use crate::odbc::handles::{self, Connection, DbcId, EnvId};
use crate::odbc::*;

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
    if let Some(error) = connect_precheck_error(dbc) {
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
        SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED => !completed.is_complete(),
        SQL_DRIVER_PROMPT => true,
        _ => unreachable!("the completion value was validated by the caller"),
    };
    if !needs_prompt {
        return Ok(ConnectPlan::Raw);
    }

    let required_only = driver_completion == SQL_DRIVER_COMPLETE_REQUIRED;
    let outcome = run_prompt(
        &engine,
        &ini,
        dsn_name.as_deref(),
        &explicit_values,
        window_handle,
        required_only,
    )
    .map_err(|error| {
        let (state, message) = prompt_error(&error);
        OdbcError::new(state, 0, message)
    })?;

    match outcome {
        Outcome::Connected { values, .. } => {
            let prompted = ordered_values(&engine, &values);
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
fn run_prompt(
    engine: &SetupEngine,
    ini: &OdbcIni,
    dsn: Option<&str>,
    explicit: &BTreeMap<String, String>,
    window_handle: SQLHWND,
    required_only: bool,
) -> Result<Outcome, EngineError> {
    let mut options = RunOptions::new(Mode::ConnectPrompt, Scope::User);
    options.dsn = dsn.map(str::to_owned);
    options.explicit = explicit.clone();
    options.hwnd = Some((window_handle as usize).to_string());
    options.required_only = required_only;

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
        let env_id = handles::alloc_env();
        let Some(env) = handles::get_env(env_id) else {
            return test_failed(None, "could not allocate the test environment");
        };
        if let Err(error) = env.establish_sidecar() {
            free_test_environment(env_id);
            return test_failed(None, error.to_string());
        }

        match allocate_test_connection(env_id, &env) {
            Ok(dbc_id) => {
                let outcome = connect_test_connection(dbc_id, &connection_string);
                free_test_connection(dbc_id, env_id);
                outcome
            }
            Err(outcome) => {
                free_test_environment(env_id);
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
            Ok(loaded) => crate::odbc::enumerate::enumerate(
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
) -> Result<DbcId, TestOutcome> {
    alloc_connect(env_id, env)
        .map(|allocated| allocated.id)
        .map_err(|error| {
            let _ = finish_alloc_connect_error(env, error);
            test_outcome_from_diagnostics(env.diags())
        })
}

#[cfg(windows)]
fn connect_test_connection(dbc_id: DbcId, connection_string: &str) -> TestOutcome {
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return test_failed(None, "the test connection handle is not available");
    };
    // Never prompt: the dialog already validated the current values, so a
    // NOPROMPT completion check distinguishes a schema failure from the live
    // connection result.
    let forwarded = match plan_connect(
        &dbc,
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
    let (return_code, _) = connect(&dbc, &forwarded, false);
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
}
