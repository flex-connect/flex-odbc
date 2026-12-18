//! Connection-open orchestration.
//!
//! This module owns the completion-mode plan, the `DSN` resolution, the
//! forwarded `connect` request, and the shared connection allocation that
//! `SQLAllocHandle(SQL_HANDLE_DBC)` and the setup dialog's Test button both
//! use. It also holds the setup dialog's production [`HostConnectionTester`],
//! one environment -> connect (`SQL_DRIVER_NOPROMPT`) -> free per Test click.
//! The C-ABI entrypoints in `odbc::ffi` are thin adapters: they validate
//! handles and arguments, then call into this module (ADR 0003 §4).

use std::sync::atomic::Ordering;
use std::time::Duration;

use flex_odbc_proto::{
    AllocConnectRequest, AuthMaterial, ConnectRequest, OAuth2Provider, request, response,
};

use crate::error::IpcError;
use crate::oauth::ConnectCancel;
use crate::oauth::cache::CacheKey;
use crate::odbc::auth;
use crate::odbc::handles::{self, Connection};
use crate::odbc::*;
use crate::setup_engine::dsn::ConnectionString;
use crate::sidecar::env_handshake_deadline;

use super::response::{
    handle_operation, handle_operation_ref, handle_request_failure, operation_succeeded,
};

#[cfg(windows)]
use std::collections::BTreeMap;

#[cfg(windows)]
use crate::config::{DriverConfig, select_driver_identifier};
#[cfg(windows)]
use crate::setup_engine::dialog::{
    ConnectionTester, EnumerateRequest, Enumerator, TestOutcome, TestRequest, Win32Dialog,
};
#[cfg(windows)]
use crate::setup_engine::dsn;
#[cfg(windows)]
use crate::setup_engine::engine::{
    EngineError, Mode, Outcome, RunOptions, SetupEngine, install_scripted_dialog,
    take_scripted_dialog,
};
#[cfg(windows)]
use crate::setup_engine::enumerate::{EnumerateLimits, EnumerateOutcome};
#[cfg(windows)]
use crate::setup_engine::registry::{OdbcIni, Scope};

/// What the completion mode decided before the connection is opened.
pub(in crate::odbc) enum ConnectPlan {
    /// Forward the application string and echo the phase-3a completion.
    Raw,
    /// Forward and echo this completed prompt string.
    Completed(String),
    /// The user cancelled a prompt.
    Cancel,
}

/// Resolve the completion mode against the setup schema.
///
/// `NOPROMPT` fails `08001` when a schema-required value is missing. `COMPLETE`
/// and `COMPLETE_REQUIRED` prompt only in that case; `PROMPT` always prompts.
/// A prompt is cancelled with `SQL_NO_DATA`. The engine is loaded lazily: a
/// mode that cannot need a prompt does not parse the schema.
#[cfg(windows)]
pub(in crate::odbc) fn plan_connect(
    dbc: &Connection,
    input: &str,
    driver_completion: SQLUSMALLINT,
    window_handle: SQLHWND,
) -> Result<ConnectPlan, SQLRETURN> {
    if let Some(return_code) = connect_precheck(dbc) {
        return Err(return_code);
    }

    let prompting = driver_completion != SQL_DRIVER_NOPROMPT;
    let Ok(explicit) = ConnectionString::parse(input) else {
        if prompting {
            dbc.diags
                .set("08001", 0, "The connection string could not be parsed");
            return Err(SQL_ERROR);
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
                    dbc.diags.set(
                        "08001",
                        0,
                        format!("Could not read the data source: {error}"),
                    );
                    return Err(SQL_ERROR);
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
            dbc.diags
                .set("IM008", 0, "Dialog failed: no setup schema is configured");
            Err(SQL_ERROR)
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
                dbc.diags.set(
                    "08001",
                    0,
                    missing_required_message(&completed.missing_required),
                );
                return Err(SQL_ERROR);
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
        dbc.diags.set(state, 0, message);
        SQL_ERROR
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
            dbc.diags
                .set("08001", 0, "The connection values are invalid");
            Err(SQL_ERROR)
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
) -> Result<ConnectPlan, SQLRETURN> {
    Ok(ConnectPlan::Raw)
}

/// Open the data source on an allocated connection object.
///
/// A resolvable `DSN` is merged with the application's keywords and the
/// completed string is forwarded; the second return value is that completed
/// string (`None` when the input was forwarded unchanged). A sidecar rejection
/// is mapped through the operation reply without re-resolving.
pub(in crate::odbc) fn connect(
    dbc: &Connection,
    connection_string: &str,
    allow_interactive: bool,
) -> (SQLRETURN, Option<String>) {
    if let Some(return_code) = connect_precheck(dbc) {
        return (return_code, None);
    }

    if connection_string.trim().is_empty() {
        dbc.diags.set("08001", 0, "The connection string is empty");
        return (SQL_ERROR, None);
    }

    let completed = resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    let return_code = connect_forwarded(dbc, forwarded, allow_interactive);
    (return_code, completed)
}

/// The checks that must precede a prompt or a forwarded request: a stored
/// configuration failure, an already-open connection, and a missing
/// environment.
fn connect_precheck(dbc: &Connection) -> Option<SQLRETURN> {
    if report_config_failure(dbc) {
        return Some(SQL_ERROR);
    }
    if dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set(
            "08002",
            0,
            "Connection name in use: the connection is already open",
        );
        return Some(SQL_ERROR);
    }
    if handles::get_env(dbc.env).is_none() {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return Some(SQL_ERROR);
    }
    None
}

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static PANIC_AFTER_ALLOC_DBC: Cell<bool> = const { Cell::new(false) };
}

/// Arm or disarm the test-only panic injected after `handles::alloc_dbc`.
#[cfg(test)]
pub(crate) fn set_panic_after_alloc_dbc(armed: bool) {
    PANIC_AFTER_ALLOC_DBC.with(|flag| flag.set(armed));
}

#[cfg(test)]
fn panic_after_alloc_dbc() -> bool {
    PANIC_AFTER_ALLOC_DBC.with(Cell::get)
}

/// Frees a freshly allocated connection token unless it is committed to the
/// caller's output handle.
struct DbcRollback {
    id: usize,
    armed: bool,
}

impl DbcRollback {
    fn new(id: usize) -> Self {
        Self { id, armed: true }
    }

    fn commit(&mut self) {
        self.armed = false;
    }
}

impl Drop for DbcRollback {
    fn drop(&mut self) {
        if self.armed {
            let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(self.id));
        }
    }
}

/// Allocate a connection under `env` exactly as `SQLAllocHandle(SQL_HANDLE_DBC)`
/// does, including its diagnostics and return codes.
///
/// A configuration-failed environment is host-only and allocates a DBC with a
/// zero connection id; the connect path reports the stored failure. On success
/// the returned code is the reply's ODBC return (`SQL_SUCCESS` or
/// `SQL_SUCCESS_WITH_INFO`). On failure the parent diagnostic is already
/// posted, and the error is the ODBC return code for the caller.
pub(crate) fn alloc_connect(
    env_id: usize,
    env: &handles::Environment,
) -> Result<(usize, SQLRETURN), SQLRETURN> {
    alloc_connect_with_deadline(env_id, env, Some(env_handshake_deadline()))
}

/// [`alloc_connect`] bounded by a caller-supplied deadline.
///
/// The setup enumeration probe passes its one shared budget here so a hung
/// `alloc_connect` cannot outlive the probe; the regular `SQLAllocHandle`
/// path keeps the fixed handshake deadline.
pub(crate) fn alloc_connect_with_deadline(
    env_id: usize,
    env: &handles::Environment,
    deadline: Option<Duration>,
) -> Result<(usize, SQLRETURN), SQLRETURN> {
    env.diags.clear();
    if env.config_failure().is_some() {
        return match handles::alloc_dbc(env_id, 0) {
            Some(id) => {
                let mut rollback = DbcRollback::new(id);
                #[cfg(test)]
                if panic_after_alloc_dbc() {
                    panic!("test panic after dbc allocation");
                }
                rollback.commit();
                Ok((id, SQL_SUCCESS))
            }
            None => Err(SQL_INVALID_HANDLE),
        };
    }
    match env.request(
        request::Body::AllocConnect(AllocConnectRequest {}),
        deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            if operation.connection_id == 0 {
                env.diags.set(
                    "08001",
                    0,
                    "The sidecar returned an invalid connection id (0)",
                );
                return Err(SQL_ERROR);
            }
            match handles::alloc_dbc(env_id, operation.connection_id) {
                Some(id) => {
                    let mut rollback = DbcRollback::new(id);
                    #[cfg(test)]
                    if panic_after_alloc_dbc() {
                        panic!("test panic after dbc allocation");
                    }
                    let return_code = handle_operation_ref(&env.diags, &operation);
                    rollback.commit();
                    Ok((id, return_code))
                }
                None => Err(SQL_INVALID_HANDLE),
            }
        }
        Ok(response::Body::Operation(operation)) => Err(handle_operation(&env.diags, operation)),
        Ok(_) => {
            env.diags.set(
                "08001",
                0,
                "The sidecar returned an unexpected response to alloc_connect",
            );
            Err(SQL_ERROR)
        }
        Err(error) => {
            let sql_state = if error.is_server_failure() {
                "HY000"
            } else if error.is_auth_failure() {
                "08S01"
            } else {
                "08001"
            };
            env.diags.set(
                sql_state,
                0,
                format!("Sidecar communication failed: {error}"),
            );
            if !error.transport_applied_fate() {
                env.shutdown();
            }
            Err(SQL_ERROR)
        }
    }
}

/// Send a `connect` request with the final connection string.
///
/// The credential family is inferred from the completed string. When the
/// sidecar advertises both auth bits the host runs the pre-connect
/// `auth_config` exchange first; `ConnectRequest.auth` is sent when the sidecar
/// advertises `supports_auth_material` (ADR 0009 decisions 3-4). An OAuth2
/// family acquires one access token, using `allow_interactive` as the
/// completion-mode consent policy (ADR 0009 decision 7).
pub(in crate::odbc) fn connect_forwarded(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
) -> SQLRETURN {
    let login_deadline = dbc.attributes.login_timeout();
    connect_forwarded_with_deadline(dbc, forwarded, allow_interactive, login_deadline)
}

/// The `connect` exchange bounded by `login_deadline` instead of the DBC's
/// `SQL_ATTR_LOGIN_TIMEOUT`.
///
/// The setup enumeration probe supplies its one shared budget here so the
/// hoisted connect cannot outlive the probe; every other caller goes through
/// [`connect_forwarded`], which reads the ODBC attribute.
fn connect_forwarded_with_deadline(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
    login_deadline: Option<Duration>,
) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env) else {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };
    // An idle-closed channel is reopened before its capability bits are read
    // and before the connect frames are sent. A failed reopen is the
    // establish-time classification on this entrypoint.
    if let Err(error) = env.ensure_sidecar(login_deadline) {
        // A relaunch that failed because its launch configuration is unusable
        // (the executable vanished or is no longer startable) is the stored
        // decision-4 `IM001`, never the transport `08001`. A genuine transport
        // re-establish failure has no stored config failure and keeps `08001`.
        if matches!(error, IpcError::Reestablish(_))
            && let Some(failure) = env.config_failure()
        {
            dbc.diags.set(failure.sql_state, 0, failure.message);
            return SQL_ERROR;
        }
        return handle_request_failure(
            &dbc.diags,
            &env,
            &error,
            "08001",
            "08001",
            "Sidecar communication failed",
        );
    }
    let capabilities = env.auth_capabilities();
    dbc.clear_oauth2_cache_key();
    dbc.clear_refresh_context();
    // A DBC cancel signals this window; the host-side consent and token waits
    // observe it, and it is re-checked before every pre-connect frame
    // (ADR 0009 decision 11).
    let cancel = dbc.connect_cancel();

    // An unparseable connection string keeps the legacy path; it carries no
    // family the host can infer.
    let parsed = ConnectionString::parse(forwarded).ok();
    let inferred = match parsed.as_ref() {
        Some(connection_string) => match auth::infer_family(connection_string) {
            Ok(family) => family,
            Err(error) => {
                dbc.diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        },
        None => auth::Family::Anonymous,
    };

    let mut selection = auth::Selection::Family(inferred);
    if capabilities.sends_auth_config() {
        if cancel.is_cancelled() {
            dbc.diags.set("HY008", 0, "Operation canceled");
            return SQL_ERROR;
        }
        let auth_is_structured = capabilities.sends_connect_auth() && parsed.is_some();
        let wire_string = auth::wire_connection_string(forwarded, auth_is_structured);
        match env.request_with_connection(
            dbc,
            |connection_id| {
                request::Body::AuthConfig(auth::auth_config_request(connection_id, &wire_string))
            },
            login_deadline,
        ) {
            Ok(response::Body::AuthConfig(reply)) => {
                if !reply.success {
                    let (state, message) = auth::auth_config_failure(&reply);
                    dbc.diags.set_reply(
                        &reply.diagnostics,
                        crate::odbc::diag::DiagRecord::new(state, 0, message),
                        SQL_ERROR,
                    );
                    return SQL_ERROR;
                }
                match auth::merge_selection(inferred, &reply) {
                    Ok(merged) => selection = merged,
                    Err(error) => {
                        dbc.diags.set(error.sql_state, 0, error.message);
                        return SQL_ERROR;
                    }
                }
            }
            Ok(response::Body::Operation(operation)) if operation.sql_state == "HY008" => {
                // A sidecar cancel can answer an in-flight auth_config with the
                // generic operation shape; the connect's own HY008 stands.
                let message = if operation.error_message.is_empty() {
                    "Operation canceled"
                } else {
                    operation.error_message.as_str()
                };
                dbc.diags.set("HY008", 0, message);
                return SQL_ERROR;
            }
            Ok(_) => {
                dbc.diags.set(
                    "HY000",
                    0,
                    "The sidecar returned an unexpected response to auth_config",
                );
                return SQL_ERROR;
            }
            Err(error) => {
                let transport_state = if error.is_auth_failure() {
                    "08S01"
                } else {
                    "08001"
                };
                return handle_request_failure(
                    &dbc.diags,
                    &env,
                    &error,
                    "HYT00",
                    transport_state,
                    "Sidecar communication failed during auth_config",
                );
            }
        }
    }

    let mut cache_key = None;
    let mut refresh_context = None;
    let auth = match selection {
        auth::Selection::Family(family) => {
            // Integrated and certificate material each also need their own
            // hello bit; a bit without `supports_auth_material` is ignored
            // (ADR 0011 §4). OAuth2 requires both `supports_auth_material` and
            // `supports_auth_config`, even with a literal access token.
            let integrated_unavailable =
                family == auth::Family::Integrated && !capabilities.sends_integrated_auth();
            let certificate_unavailable =
                family == auth::Family::Certificate && !capabilities.sends_certificate_auth();
            let oauth2_unavailable =
                family == auth::Family::OAuth2 && !capabilities.sends_auth_config();
            if !capabilities.sends_connect_auth()
                || integrated_unavailable
                || certificate_unavailable
                || oauth2_unavailable
            {
                if family.requires_auth_material() {
                    dbc.diags.set(
                        "IM001",
                        0,
                        format!(
                            "The sidecar does not support {} authentication",
                            family.name()
                        ),
                    );
                    return SQL_ERROR;
                }
                None
            } else if family == auth::Family::Integrated {
                // The completion mode is the whole policy: the sidecar owns the
                // SSPI exchange and the identity (ADR 0011 decisions 2 and 5).
                Some(auth::integrated_material(allow_interactive))
            } else {
                match parsed.as_ref() {
                    Some(connection_string) => {
                        match auth::build_validated_material(family, connection_string) {
                            Ok(material) => Some(material),
                            Err(error) => {
                                dbc.diags.set(error.sql_state, 0, error.message);
                                return SQL_ERROR;
                            }
                        }
                    }
                    None => None,
                }
            }
        }
        auth::Selection::OAuth2Acquire(provider) => {
            if !capabilities.sends_connect_auth() || !capabilities.sends_auth_config() {
                dbc.diags.set(
                    "IM001",
                    0,
                    "The sidecar does not support OAuth2 authentication",
                );
                return SQL_ERROR;
            }
            let (material, key, context) =
                match acquire_oauth2(dbc, parsed.as_ref(), &provider, allow_interactive, cancel) {
                    Ok(acquisition) => acquisition,
                    Err(return_code) => return return_code,
                };
            cache_key = key;
            refresh_context = Some(context);
            Some(material)
        }
    };

    // A cancel during the host-side consent or token wait abandons the connect
    // here: no `connect` request is sent (ADR 0009 decision 11).
    if cancel.is_cancelled() {
        dbc.diags.set("HY008", 0, "Operation canceled");
        return SQL_ERROR;
    }

    let wire_string = auth::wire_connection_string(forwarded, auth.is_some());
    match env.request_with_connection_then(
        dbc,
        |connection_id| {
            request::Body::Connect(ConnectRequest {
                connection_id,
                connection_string: wire_string,
                auth,
            })
        },
        login_deadline,
        |reply| {
            // Record the connected state before the request slot is released,
            // so the idle thread cannot close the channel between a successful
            // connect and this transition.
            if let response::Body::Operation(operation) = reply
                && operation_succeeded(operation)
            {
                dbc.connected.store(true, Ordering::Release);
                env.connection_connected();
            }
        },
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            dbc.ever_connected.store(true, Ordering::Release);
            if let Some(key) = cache_key {
                dbc.remember_oauth2_cache_key(key);
            }
            if let Some(context) = refresh_context {
                dbc.remember_refresh_context(std::sync::Arc::new(context));
            }
            handle_operation_ref(&dbc.diags, &operation)
        }
        Ok(response::Body::Operation(operation)) => {
            // A token the sidecar rejected must not be served from the cache
            // to the next connect.
            if operation.sql_state == auth::STATE_AUTHORIZATION {
                if let Some(key) = cache_key {
                    crate::oauth::cache::TokenCache::global().evict(&key);
                }
            }
            handle_operation(&dbc.diags, operation)
        }
        Ok(_) => {
            dbc.diags.set(
                "08001",
                0,
                "The sidecar returned an unexpected response to connect",
            );
            SQL_ERROR
        }
        Err(error) => {
            let transport_state = if error.is_auth_failure() {
                "08S01"
            } else {
                "08001"
            };
            handle_request_failure(
                &dbc.diags,
                &env,
                &error,
                "HYT00",
                transport_state,
                "Sidecar communication failed",
            )
        }
    }
}

/// Acquire one OAuth2 access token for the connect.
///
/// The sidecar provider supplies every provider setting; the parsed
/// application string supplies only the host-side OAuth2 keys (secret, tokens,
/// proxy) and `UID`. The config parser needs a string even when the
/// application supplied no parseable keys, so an absent one becomes the empty
/// connection string. A failure posts its diagnostic on the connection and
/// yields `SQL_ERROR`; a success yields the wire material, the token's cache
/// partition, and the refresh context for the session.
fn acquire_oauth2(
    dbc: &Connection,
    parsed: Option<&ConnectionString>,
    provider: &OAuth2Provider,
    allow_interactive: bool,
    cancel: &ConnectCancel,
) -> Result<(AuthMaterial, Option<CacheKey>, auth::RefreshContext), SQLRETURN> {
    let explicit = parsed.cloned().unwrap_or_else(empty_connection_string);
    auth::oauth2_material(&explicit, provider, allow_interactive, Some(cancel)).map_err(|error| {
        dbc.diags.set(error.sql_state, 0, error.message);
        SQL_ERROR
    })
}

/// An empty connection string, used when the sidecar selects OAuth2 and the
/// application supplied no parseable family keys.
fn empty_connection_string() -> ConnectionString {
    ConnectionString::parse("").expect("the empty connection string is valid")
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
fn resolved_connection_string(connection_string: &str) -> Option<String> {
    crate::setup_engine::registry::OdbcIni::from_env().resolve(connection_string)
}

#[cfg(not(windows))]
fn resolved_connection_string(_connection_string: &str) -> Option<String> {
    None
}

/// Post the environment's stored configuration failure on `dbc`, returning
/// whether there was one. A config-failed environment never spawned a sidecar,
/// so this check precedes every request and DSN resolution.
pub(in crate::odbc) fn report_config_failure(dbc: &Connection) -> bool {
    let Some(env) = handles::get_env(dbc.env) else {
        return false;
    };
    match env.config_failure() {
        Some(failure) => {
            dbc.diags.set(failure.sql_state, 0, failure.message);
            true
        }
        None => false,
    }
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

    if let Some(mut dialog) = take_scripted_dialog() {
        let mut enumerator = HostEnumerator::new();
        let outcome = engine.run_with_enumerator(ini, &options, Some(&mut dialog), &mut enumerator);
        install_scripted_dialog(dialog);
        outcome
    } else {
        let mut dialog = Win32Dialog::new(
            window_handle as isize,
            Box::new(HostConnectionTester::new()),
            Box::new(HostEnumerator::new()),
        );
        let mut enumerator = HostEnumerator::new();
        engine.run_with_enumerator(ini, &options, Some(&mut dialog), &mut enumerator)
    }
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
fn prompt_error(error: &EngineError) -> (&'static str, String) {
    match error {
        EngineError::Provider(_) => ("IM008", format!("Dialog failed: {error}")),
        EngineError::ProviderInvalid { .. } | EngineError::Registry(_) => {
            ("08001", format!("{error}"))
        }
        EngineError::MissingSchema
        | EngineError::SchemaNotAbsolute { .. }
        | EngineError::SchemaIo { .. }
        | EngineError::Schema(_)
        | EngineError::EmptyDriver => ("IM008", format!("Dialog failed: {error}")),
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
            return test_failed(None, error);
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
            Ok(loaded) => crate::setup_engine::enumerate::enumerate(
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
    env_id: usize,
    env: &handles::Environment,
) -> Result<usize, TestOutcome> {
    alloc_connect(env_id, env)
        .map(|(dbc_id, _)| dbc_id)
        .map_err(|_| test_outcome_from_diagnostics(&env.diags))
}

#[cfg(windows)]
fn connect_test_connection(dbc_id: usize, connection_string: &str) -> TestOutcome {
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
        Err(_) => return test_outcome_from_diagnostics(&dbc.diags),
    };
    let (return_code, _) = connect(&dbc, &forwarded, false);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        return TestOutcome::Success;
    }
    test_outcome_from_diagnostics(&dbc.diags)
}

/// Send `connection_string` exactly as the caller rendered it: no prompt and no
/// DSN merge, mirroring the Test path's `SQL_DRIVER_NOPROMPT` connect, under
/// the caller's `deadline`. The caller reads the DBC diagnostics on failure.
#[cfg(windows)]
pub(crate) fn connect_with_string(
    dbc: &Connection,
    connection_string: &str,
    deadline: Option<Duration>,
) -> SQLRETURN {
    connect_forwarded_with_deadline(dbc, connection_string, false, deadline)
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

/// Free the DBC (which releases its sidecar session) then the ENV, which
/// reaps the sidecar. The DBC must go first because a live child blocks the ENV
/// free.
#[cfg(windows)]
pub(crate) fn free_test_connection(dbc_id: usize, env_id: usize) {
    if let Some(dbc) = handles::get_dbc(dbc_id) {
        dbc.release();
    }
    let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id));
    free_test_environment(env_id);
}

#[cfg(windows)]
pub(crate) fn free_test_environment(env_id: usize) {
    if let Some(env) = handles::get_env(env_id) {
        env.dissolve(env_handshake_deadline());
    }
    let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id));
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
    use std::sync::{Arc, Mutex};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::Status;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse};
    use flex_odbc_proto::{
        AuthConfigResponse, AuthMaterial, AuthMethod, HelloResponse, OAuth2TokenResponseFields,
        OperationResponse, Request, Response, auth_material, request, response,
    };

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::oauth::interactive::interactive_allowed;
    use crate::odbc::handles;
    use crate::sidecar::Sidecar;
    use crate::transport::GrpcClientPlan;

    #[derive(Clone, Copy)]
    struct Caps {
        material: bool,
        config: bool,
        integrated: bool,
        certificate: bool,
    }

    impl Caps {
        fn both() -> Self {
            Self {
                material: true,
                config: true,
                integrated: true,
                certificate: true,
            }
        }
    }

    #[derive(Default)]
    struct Recorded {
        caps: Option<Caps>,
        auth_config: AuthConfigResponse,
        auth_config_requests: usize,
        auths: Vec<Option<AuthMaterial>>,
        connection_strings: Vec<String>,
        hello_integrated: Vec<bool>,
        hello_certificate: Vec<bool>,
    }

    struct Recording {
        state: Arc<Mutex<Recorded>>,
    }

    #[async_trait]
    impl SidecarService for Recording {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = {
                let mut state = self.state.lock().expect("state");
                let caps = state.caps.expect("caps installed");
                match request.body {
                    Some(request::Body::Hello(hello)) => {
                        state.hello_integrated.push(hello.supports_integrated_auth);
                        state
                            .hello_certificate
                            .push(hello.supports_certificate_auth);
                        response::Body::Hello(HelloResponse {
                            version: PROTOCOL_VERSION,
                            implementation: "connect-test".to_owned(),
                            supports_cancel: false,
                            supports_auth_material: caps.material,
                            supports_auth_config: caps.config,
                            supports_static_cursor: false,
                            supports_auth_refresh: false,
                            supports_output_parameters: false,
                            supports_integrated_auth: caps.integrated,
                            supports_certificate_auth: caps.certificate,
                            supports_bookmarks: false,
                            supports_set_pos: false,
                            supports_enumeration: false,
                            supports_wide_decimal: false,
                            unimplemented_functions: Vec::new(),
                        })
                    }
                    Some(request::Body::AuthConfig(_)) => {
                        state.auth_config_requests += 1;
                        response::Body::AuthConfig(state.auth_config.clone())
                    }
                    Some(request::Body::Connect(connect)) => {
                        state.auths.push(connect.auth.clone());
                        state
                            .connection_strings
                            .push(connect.connection_string.clone());
                        response::Body::Operation(OperationResponse {
                            success: true,
                            connection_id: connect.connection_id,
                            ..Default::default()
                        })
                    }
                    _ => response::Body::Operation(OperationResponse {
                        success: true,
                        connection_id: 1,
                        ..Default::default()
                    }),
                }
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    struct Fixture {
        env_id: usize,
        dbc_id: usize,
        dbc: Arc<crate::odbc::handles::Connection>,
        state: Arc<Mutex<Recorded>>,
        _server: TestServer,
    }

    impl Fixture {
        fn new(caps: Caps, mut auth_config: AuthConfigResponse) -> Self {
            auth_config.success = true;
            let state = Arc::new(Mutex::new(Recorded {
                caps: Some(caps),
                auth_config,
                ..Default::default()
            }));
            let server = TestServer::start(Recording {
                state: Arc::clone(&state),
            });
            let env_id = handles::alloc_env();
            let env = handles::get_env(env_id).expect("environment");
            let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("sidecar");
            let next_request_id =
                crate::sidecar::run_handshake(&sidecar, 0, WAIT).expect("handshake");
            let plan = GrpcClientPlan {
                uri_host: "127.0.0.1".to_owned(),
                port: 1,
                server_name: "localhost".to_owned(),
                loopback: true,
                cert_pem: None,
                key_pem: None,
                token: None,
                token_property: None,
                idle_timeout: None,
                max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
                pin: None,
                launch: None,
            };
            env.install_sidecar(Arc::new(sidecar), plan, next_request_id);
            let dbc_id = handles::alloc_dbc(env_id, 7).expect("connection");
            let dbc = handles::get_dbc(dbc_id).expect("connection object");
            Self {
                env_id,
                dbc_id,
                dbc,
                state,
                _server: server,
            }
        }

        fn integrated_allow_ui(&self) -> Option<bool> {
            let state = self.state.lock().expect("state");
            match state.auths.last()?.as_ref()?.kind.as_ref()? {
                auth_material::Kind::Integrated(integrated) => Some(integrated.allow_ui),
                _ => None,
            }
        }

        fn connect_count(&self) -> usize {
            self.state.lock().expect("state").connection_strings.len()
        }

        fn auth_config_count(&self) -> usize {
            self.state.lock().expect("state").auth_config_requests
        }

        fn diagnostic(&self) -> String {
            self.dbc
                .diags
                .records()
                .first()
                .map(|record| format!("{}: {}", record.state_str(), record.message))
                .unwrap_or_default()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(self.dbc_id)),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(self.env_id)),
                SQL_SUCCESS
            );
        }
    }

    fn integrated_config() -> AuthConfigResponse {
        AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Integrated as i32],
            required: AuthMethod::Integrated as i32,
            ..Default::default()
        }
    }

    // --- The `allow_ui` policy (ADR 0011 decision 5) ---

    #[test]
    fn connect_sets_allow_ui_false() {
        // SQLConnect and SQLConnectW both pass `false` down this path.
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "Trusted_Connection=yes", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.integrated_allow_ui(), Some(false));
    }

    #[test]
    fn driver_connect_noprompt_sets_allow_ui_false() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let allow_interactive = interactive_allowed(SQL_DRIVER_NOPROMPT);
        assert!(!allow_interactive);
        let (return_code, _) = connect(&fixture.dbc, "Trusted_Connection=yes", allow_interactive);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.integrated_allow_ui(), Some(false));
    }

    #[test]
    fn driver_connect_prompt_complete_and_complete_required_set_allow_ui_true() {
        for mode in [
            SQL_DRIVER_PROMPT,
            SQL_DRIVER_COMPLETE,
            SQL_DRIVER_COMPLETE_REQUIRED,
        ] {
            let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
            let allow_interactive = interactive_allowed(mode);
            assert!(allow_interactive, "mode {mode}");
            let (return_code, _) =
                connect(&fixture.dbc, "Trusted_Connection=yes", allow_interactive);
            assert_eq!(return_code, SQL_SUCCESS, "mode {mode}");
            assert_eq!(fixture.integrated_allow_ui(), Some(true), "mode {mode}");
        }
    }

    #[test]
    fn wide_connect_entrypoints_share_the_allow_ui_policy() {
        // SQLConnectW passes `false`; SQLDriverConnectW uses the same
        // `interactive_allowed` mapping as its ANSI form.
        assert!(!interactive_allowed(SQL_DRIVER_NOPROMPT));
        for mode in [
            SQL_DRIVER_PROMPT,
            SQL_DRIVER_COMPLETE,
            SQL_DRIVER_COMPLETE_REQUIRED,
        ] {
            assert!(interactive_allowed(mode), "wide mode {mode}");
        }
    }

    // --- Capability gate and the auth-config merge (ADR 0011 §§4 and 7) ---

    #[test]
    fn integrated_bit_is_ignored_without_supports_auth_material() {
        let fixture = Fixture::new(
            Caps {
                material: false,
                config: false,
                integrated: true,
                certificate: false,
            },
            AuthConfigResponse::default(),
        );
        let (return_code, _) = connect(&fixture.dbc, "Trusted_Connection=yes", false);
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.connect_count(), 0, "no material may be sent");
    }

    #[test]
    fn sidecar_without_the_material_bit_rejects_integrated_im001() {
        let fixture = Fixture::new(
            Caps {
                material: false,
                config: true,
                integrated: true,
                certificate: false,
            },
            AuthConfigResponse::default(),
        );
        let (return_code, _) = connect(&fixture.dbc, "Trusted_Connection=yes", false);
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.connect_count(), 0);
    }

    #[test]
    fn required_integrated_without_the_bit_is_im001() {
        let fixture = Fixture::new(
            Caps {
                material: true,
                config: true,
                integrated: false,
                certificate: false,
            },
            integrated_config(),
        );
        let (return_code, _) = connect(&fixture.dbc, "Server=db", false);
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.connect_count(), 0);
    }

    #[test]
    fn required_integrated_sends_integrated_material_and_applies_completion_policy() {
        for allow_interactive in [false, true] {
            let fixture = Fixture::new(Caps::both(), integrated_config());
            let (return_code, _) = connect(&fixture.dbc, "Server=db", allow_interactive);
            assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
            assert_eq!(
                fixture.integrated_allow_ui(),
                Some(allow_interactive),
                "allow_ui follows the completion mode"
            );
        }
    }

    #[test]
    fn connection_string_is_redacted_and_never_logged() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let text = "Trusted_Connection=yes;PWD=forward-sentinel;Server=db";
        let (return_code, _) = connect(&fixture.dbc, text, false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        let state = fixture.state.lock().expect("state");
        assert_eq!(
            state.connection_strings[0], "Trusted_Connection=yes;Server=db",
            "structured auth removes PWD from the wire"
        );
        let debug = format!("{:?}", state.auths[0]);
        assert!(!debug.contains("forward-sentinel"), "{debug}");
        drop(state);
        assert!(
            !fixture.diagnostic().contains("forward-sentinel"),
            "no value reaches a diagnostic"
        );
    }

    // --- Certificate capability gate and merge (ADR 0011 §§4-7) ---

    #[test]
    fn certificate_without_the_bit_reports_im001() {
        let fixture = Fixture::new(
            Caps {
                material: true,
                config: true,
                integrated: false,
                certificate: false,
            },
            AuthConfigResponse::default(),
        );
        let (return_code, _) = connect(
            &fixture.dbc,
            "CertificateThumbprint=0123456789abcdef0123456789abcdef01234567",
            false,
        );
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.connect_count(), 0, "no connect may be sent");
    }

    #[test]
    fn certificate_valid_selector_sends_material() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let text = "CertificateThumbprint=0123456789abcdef0123456789abcdef01234567";
        let (return_code, _) = connect(&fixture.dbc, text, false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        let state = fixture.state.lock().expect("state");
        assert_eq!(state.connection_strings[0], text);
        assert!(
            matches!(
                state.auths[0].as_ref().and_then(|auth| auth.kind.as_ref()),
                Some(auth_material::Kind::Certificate(_))
            ),
            "{:?}",
            state.auths[0]
        );
    }

    #[test]
    fn required_certificate_with_a_selector_sends_it() {
        let fixture = Fixture::new(
            Caps::both(),
            AuthConfigResponse {
                success: true,
                methods: vec![AuthMethod::Certificate as i32],
                required: AuthMethod::Certificate as i32,
                ..Default::default()
            },
        );
        let (return_code, _) = connect(
            &fixture.dbc,
            "CertificateFile=C:\\flex-test\\client.pfx",
            false,
        );
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.connect_count(), 1);
    }

    #[test]
    fn required_certificate_without_a_selector_is_im001_naming_the_two_keys() {
        let fixture = Fixture::new(
            Caps::both(),
            AuthConfigResponse {
                success: true,
                methods: vec![AuthMethod::Certificate as i32],
                required: AuthMethod::Certificate as i32,
                ..Default::default()
            },
        );
        let (return_code, _) = connect(&fixture.dbc, "Server=db", false);
        assert_eq!(return_code, SQL_ERROR);
        let diagnostic = fixture.diagnostic();
        assert!(diagnostic.starts_with("IM001"), "{diagnostic}");
        assert!(diagnostic.contains("CertificateThumbprint"), "{diagnostic}");
        assert!(diagnostic.contains("CertificateFile"), "{diagnostic}");
        assert_eq!(fixture.connect_count(), 0, "no connect may be sent");
    }

    #[test]
    fn explicit_family_wins_over_required_certificate() {
        let fixture = Fixture::new(
            Caps::both(),
            AuthConfigResponse {
                success: true,
                methods: vec![AuthMethod::Certificate as i32],
                required: AuthMethod::Certificate as i32,
                ..Default::default()
            },
        );
        let (return_code, _) = connect(&fixture.dbc, "UID=u;PWD=p", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        let state = fixture.state.lock().expect("state");
        assert!(
            matches!(
                state.auths[0].as_ref().and_then(|auth| auth.kind.as_ref()),
                Some(auth_material::Kind::Basic(_))
            ),
            "the host must not switch families: {:?}",
            state.auths[0]
        );
    }

    #[test]
    fn empty_methods_list_keeps_host_certificate_inference() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(
            &fixture.dbc,
            "CertificateThumbprint=0123456789abcdef0123456789abcdef01234567",
            false,
        );
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.connect_count(), 1);
    }

    // --- The two OAuth2 acquisition arms share one acquisition helper (F17) ---

    fn oauth2_config_with_invalid_token_fields() -> AuthConfigResponse {
        AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: Some(OAuth2Provider {
                authorization_endpoint: "https://issuer.example/authorize".to_owned(),
                token_endpoint: "https://issuer.example/token".to_owned(),
                default_client_id: "sidecar-client".to_owned(),
                token_response_fields: Some(OAuth2TokenResponseFields {
                    expiry_mode: 99,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn explicit_and_sidecar_selected_oauth2_share_one_acquisition_arm() {
        // `auth::oauth2_material` validates the sidecar token-response map
        // before any token request, so this is a deterministic pre-network
        // outcome that both arms must report identically once the duplicated
        // acquisition code is one shared helper.
        // Arm A: an explicit host-side OAuth2 key selects OAuth2 and the
        // sidecar provider supplies the configuration.
        let family_fixture = Fixture::new(Caps::both(), oauth2_config_with_invalid_token_fields());
        let (family_code, _) = connect(
            &family_fixture.dbc,
            "OAuth2AccessToken=literal;OAuth2ClientSecret=s;Server=db",
            false,
        );
        // Arm B: no OAuth2 key infers Anonymous; the sidecar's required OAuth2
        // yields `Selection::OAuth2Acquire(provider)`.
        let acquire_fixture = Fixture::new(Caps::both(), oauth2_config_with_invalid_token_fields());
        let (acquire_code, _) = connect(&acquire_fixture.dbc, "Server=db", false);

        assert_eq!(family_code, SQL_ERROR);
        assert_eq!(acquire_code, SQL_ERROR);
        let family = family_fixture.diagnostic();
        let acquire = acquire_fixture.diagnostic();
        assert!(
            family
                .starts_with("IM001: the sidecar token-response expiry mode is not a known value"),
            "{family}"
        );
        assert_eq!(
            acquire, family,
            "both arms report the same acquisition outcome"
        );
        assert_eq!(family_fixture.connect_count(), 0, "no connect request");
        assert_eq!(acquire_fixture.connect_count(), 0, "no connect request");
    }

    #[test]
    fn oauth2_requires_both_auth_capability_bits() {
        for caps in [
            Caps {
                material: true,
                config: false,
                integrated: false,
                certificate: false,
            },
            Caps {
                material: false,
                config: true,
                integrated: false,
                certificate: false,
            },
        ] {
            for text in [
                "OAuth2AccessToken=literal",
                "OAuth2ClientSecret=secret",
                "OAuth2RefreshToken=refresh",
            ] {
                let fixture = Fixture::new(caps, AuthConfigResponse::default());
                let (return_code, _) = connect(&fixture.dbc, text, false);
                assert_eq!(return_code, SQL_ERROR, "{text}");
                assert!(
                    fixture.diagnostic().starts_with("IM001"),
                    "{text}: {}",
                    fixture.diagnostic()
                );
                assert_eq!(fixture.connect_count(), 0, "{text}: no connect");
                assert_eq!(
                    fixture.auth_config_count(),
                    0,
                    "{text}: no auth_config is sent"
                );
            }
        }
    }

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
