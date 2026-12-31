//! Connection-open orchestration.
//!
//! This module owns the completion-mode plan, the `DSN` resolution, the
//! forwarded `connect` request, and the shared connection allocation that
//! `SQLAllocHandle(SQL_HANDLE_DBC)` and the setup dialog's Test button both
//! use. It also holds the setup dialog's production [`HostConnectionTester`],
//! one environment -> connect (`SQL_DRIVER_NOPROMPT`) -> free per Test click.
//! The C-ABI entrypoints in `odbc::ffi` are thin adapters: they validate
//! handles and arguments, then call into this module (ADR 0003 §4).

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{
    AllocConnectRequest, AttributeScope, AuthMaterial, BrowseConnectRequest, BrowseConnectResponse,
    ConnectRequest, Diagnostic, FreeConnectRequest, OAuth2Provider, OperationResponse,
    OperationStatus, SetAttributeRequest, request, response, set_attribute_request,
};

use crate::config::{RegistryLocation, select_driver_identifier};
use crate::connstr::ConnectionString;
use crate::error::{ConfigError, IpcError};
use crate::oauth::ConnectCancel;
use crate::oauth::cache::CacheKey;
use crate::odbc::attributes::AutocommitMirror;
use crate::odbc::auth;
use crate::odbc::diag::{
    DiagOrigin, DiagRecord, SqlState, StateCode, reply_warning_fallback,
    sidecar_communication_message, unexpected_reply_message,
};
use crate::odbc::error::{ErrorRecords, Fate, OdbcError, SqlOk};
use crate::odbc::handles::{
    self, Connection, DbcId, EnvId, Session, SessionEstablishError, WireConnId, finish, finish_dbc,
    finish_session,
};
use crate::odbc::info;
use crate::odbc::sql_normalize::{Normalizer, SqlDialect};
use crate::odbc::*;
use crate::sidecar::{EstablishFailure, env_handshake_deadline};

use super::response::{StatusReply, handle_operation, operation_succeeded, request_failure};

pub(in crate::odbc) use super::setup_glue::plan_connect;
#[cfg(windows)]
pub use super::setup_glue::{HostConnectionTester, HostEnumerator};

use super::setup_glue::{RetryPromptOutcome, retry_prompt};

/// What the completion mode decided before the connection is opened.
pub(in crate::odbc) enum ConnectPlan {
    /// Forward the application string and echo the phase-3a completion.
    Raw,
    /// Forward and echo this completed prompt string.
    Completed(String),
    /// The user cancelled a prompt.
    Cancel,
}

/// The shared `SQLDriverConnect` flow outcome, used by ANSI and wide.
pub(in crate::odbc) enum DriverConnectOutcome {
    /// The user cancelled a prompt (`SQL_NO_DATA`, no diagnostic, no output).
    Cancelled,
    /// A prompt/host failure that posts its own diagnostic.
    Failed(OdbcError),
    /// The connect attempt finished; `echo` is `Some` only on success, when the
    /// entrypoint writes the `OutConnectionString`.
    Connection {
        return_code: SQLRETURN,
        echo: Option<String>,
    },
}

/// The structured result of the initial raw connect attempt.
struct DriverConnectAttempt {
    return_code: SQLRETURN,
    completed: Option<String>,
    reply_state: Option<String>,
    password_capable: bool,
}

impl DriverConnectAttempt {
    fn failed(return_code: SQLRETURN) -> Self {
        Self {
            return_code,
            completed: None,
            reply_state: None,
            password_capable: false,
        }
    }
}

/// Run the completion-mode plan, the connect attempt, the optional `28000`
/// retry prompt, and the echo computation used by both `SQLDriverConnect`
/// entrypoints.
pub(in crate::odbc) fn driver_connect(
    dbc: &Connection,
    connection_string: &str,
    driver_completion: SQLUSMALLINT,
    window_handle: SQLHWND,
) -> DriverConnectOutcome {
    let plan = match plan_connect(dbc, connection_string, driver_completion, window_handle) {
        Ok(plan) => plan,
        Err(error) => return DriverConnectOutcome::Failed(error),
    };
    let allow_interactive = crate::oauth::interactive::interactive_allowed(driver_completion);
    let prompted = matches!(plan, ConnectPlan::Completed(_));
    let (return_code, completed, reply_state, password_capable) = match plan {
        ConnectPlan::Cancel => return DriverConnectOutcome::Cancelled,
        ConnectPlan::Raw => {
            let attempt = connect_attempt(dbc, connection_string, allow_interactive);
            (
                attempt.return_code,
                attempt.completed,
                attempt.reply_state,
                attempt.password_capable,
            )
        }
        ConnectPlan::Completed(completed) => {
            update_server_name(dbc, &completed);
            let return_code = connect_forwarded(dbc, &completed, allow_interactive);
            (return_code, Some(completed), None, false)
        }
    };
    if is_connect_success(return_code) {
        let echo_source = completed.as_deref().unwrap_or(connection_string);
        let echo = auth::echo_connection_string(&ConnectionString::parse_lenient(echo_source));
        return DriverConnectOutcome::Connection {
            return_code,
            echo: Some(echo),
        };
    }

    if !prompted
        && matches!(
            driver_completion,
            SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED
        )
        && reply_state.as_deref() == Some(auth::STATE_AUTHORIZATION)
        && password_capable
    {
        match retry_prompt(dbc, connection_string, driver_completion, window_handle) {
            Ok(RetryPromptOutcome::NotApplicable) => {}
            Ok(RetryPromptOutcome::Cancelled) => return DriverConnectOutcome::Cancelled,
            Ok(RetryPromptOutcome::Completed(retry_string)) => {
                update_server_name(dbc, &retry_string);
                let retry_code = connect_forwarded_rebinding(dbc, &retry_string, allow_interactive);
                if !is_connect_success(retry_code) {
                    return DriverConnectOutcome::Connection {
                        return_code: retry_code,
                        echo: None,
                    };
                }
                let echo =
                    auth::echo_connection_string(&ConnectionString::parse_lenient(&retry_string));
                return DriverConnectOutcome::Connection {
                    return_code: retry_code,
                    echo: Some(echo),
                };
            }
            Err(error) => return DriverConnectOutcome::Failed(error),
        }
    }

    DriverConnectOutcome::Connection {
        return_code,
        echo: None,
    }
}

fn is_connect_success(return_code: SQLRETURN) -> bool {
    matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO)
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
    let attempt = connect_attempt(dbc, connection_string, allow_interactive);
    (attempt.return_code, attempt.completed)
}

/// The shared `SQLBrowseConnect` flow outcome, used by ANSI and wide.
pub(in crate::odbc) enum BrowseConnectOutcome {
    /// A browse level is returned and the sequence stays active.
    NeedData(String),
    /// The browse sequence completed and the connection is open.
    Complete {
        output: String,
        return_code: SQLRETURN,
    },
    /// The browse sequence failed; diagnostics are already posted and no
    /// output string is written.
    Failed,
}

/// Open or continue a browse sequence on an allocated connection object.
pub(in crate::odbc) fn browse_connect(
    dbc: &Connection,
    connection_string: &str,
) -> BrowseConnectOutcome {
    if dbc.browse_active() {
        return continue_browse_connect(dbc, connection_string);
    }

    let env = dbc.env().clone();
    let location = resolve_connection_location(connection_string);
    if connect_precheck_for_location(dbc, &location).is_some() {
        return BrowseConnectOutcome::Failed;
    }
    if !has_browse_keyword(connection_string) {
        dbc.diags().set(
            SqlState::UnableToConnect,
            0,
            "The browse request connection string must contain the DSN or DRIVER keyword",
        );
        return BrowseConnectOutcome::Failed;
    }

    let completed = super::setup_glue::resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    if completed.is_some() {
        update_server_name(dbc, forwarded);
    }
    let login_deadline = dbc.attributes().login_timeout();
    let target_location = resolve_connection_location(forwarded);
    let target_session = match session_for_connect(&env, &target_location) {
        Ok(session) => session,
        Err(error) => {
            finish_dbc(dbc.diags(), &env, dbc, Err(error));
            return BrowseConnectOutcome::Failed;
        }
    };
    if let Err(error) = ensure_connect_sidecar(&env, &target_session, login_deadline) {
        finish_session(dbc.diags(), &target_session, Err(error));
        return BrowseConnectOutcome::Failed;
    }
    if dbc.connect_cancel().is_cancelled() {
        dbc.diags()
            .set(SqlState::OperationCanceled, 0, "Operation canceled");
        return BrowseConnectOutcome::Failed;
    }
    if !target_session.capabilities().supports_browse_connect {
        dbc.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support SQLBrowseConnect",
        );
        return BrowseConnectOutcome::Failed;
    }

    // Auth resolution and capability gates run before binding and any
    // request (ADR 0009 decision 9, 2026-12-30 amendment).
    let capabilities = target_session.auth_capabilities();
    let (request_string, auth) = match build_browse_auth(capabilities, forwarded) {
        Ok(resolved) => resolved,
        Err(error) => {
            let _ = finish_dbc(dbc.diags(), &env, dbc, Err(error));
            return BrowseConnectOutcome::Failed;
        }
    };

    let current_session = env.session_for_dbc(dbc);
    let reusing_binding =
        Arc::ptr_eq(&current_session, &target_session) && dbc.connection_id().get() != 0;
    if !reusing_binding {
        dbc.attributes().reset_autocommit();
        match bind_connection(dbc, &env, &target_session, login_deadline) {
            Ok(BindOutcome::Bound(warnings)) => {
                if !warnings.is_empty() {
                    let mut records = dbc.diags().records();
                    records.extend(warnings);
                    finish_session(dbc.diags(), &target_session, Ok(SqlOk::WithInfo(records)));
                }
            }
            Ok(BindOutcome::FailedSilent(_, warnings)) => {
                post_replay_warnings(dbc, warnings);
                terminate_browse_binding(dbc);
                return BrowseConnectOutcome::Failed;
            }
            Err(error) => {
                finish_session(dbc.diags(), &target_session, Err(error));
                terminate_browse_binding(dbc);
                return BrowseConnectOutcome::Failed;
            }
        }
    }
    dbc.set_browse_active();
    send_browse_connect_request(dbc, request_string, auth)
}

/// Resolve the browse request's redacted wire string and structured auth
/// material from its input, matching the connect family inference and
/// capability gates (ADR 0009 decision 9, 2026-12-30 amendment).
fn build_browse_auth(
    capabilities: auth::AuthCapabilities,
    input: &str,
) -> Result<(String, Option<AuthMaterial>), OdbcError> {
    let wire_string = auth::wire_connection_string(input);
    let Ok(parsed) = ConnectionString::parse(input) else {
        // An unparseable string infers Anonymous and sends no material.
        return Ok((wire_string, None));
    };
    let family = auth::infer_family(&parsed)?;
    let integrated_unavailable =
        family == auth::Family::Integrated && !capabilities.sends_integrated_auth();
    let certificate_unavailable =
        family == auth::Family::Certificate && !capabilities.sends_certificate_auth();
    let oauth2_unavailable = family == auth::Family::OAuth2 && !capabilities.sends_auth_config();
    if !capabilities.sends_connect_auth()
        || integrated_unavailable
        || certificate_unavailable
        || oauth2_unavailable
    {
        if family.requires_auth_material() {
            return Err(OdbcError::new(
                SqlState::DriverDoesNotSupportFunction,
                0,
                format!(
                    "The sidecar does not support {} authentication",
                    family.name()
                ),
            ));
        }
        return Ok((wire_string, None));
    }
    let material = if family == auth::Family::Integrated {
        // The browse completion mode allows interactive UI.
        auth::integrated_material(true)
    } else {
        auth::build_validated_material(family, &parsed)?
    };
    Ok((wire_string, Some(material)))
}

/// Continue an active browse sequence: resolve auth before sending, and on a
/// resolution or capability failure terminate the sequence and release the
/// binding.
fn continue_browse_connect(dbc: &Connection, input: &str) -> BrowseConnectOutcome {
    let env = dbc.env().clone();
    let session = env.session_for_dbc(dbc);
    let capabilities = session.auth_capabilities();
    let (request_string, auth) = match build_browse_auth(capabilities, input) {
        Ok(resolved) => resolved,
        Err(error) => {
            let _ = finish_dbc(dbc.diags(), &env, dbc, Err(error));
            terminate_browse_binding(dbc);
            return BrowseConnectOutcome::Failed;
        }
    };
    send_browse_connect_request(dbc, request_string, auth)
}

/// Whether a first-call browse request names a `DSN` (non-blank) or `DRIVER`.
fn has_browse_keyword(connection_string: &str) -> bool {
    let parsed = ConnectionString::parse_lenient(connection_string);
    parsed.get("DSN").is_some_and(|value| {
        !value
            .trim_matches(|ch: char| ch.is_ascii_whitespace())
            .is_empty()
    }) || parsed.get("DRIVER").is_some()
}

/// Send one `browse_connect` request on the existing connection binding and
/// map its reply.
fn send_browse_connect_request(
    dbc: &Connection,
    request_string: String,
    auth: Option<AuthMaterial>,
) -> BrowseConnectOutcome {
    let env = dbc.env().clone();
    let login_deadline = dbc.attributes().login_timeout();
    let session = env.session_for_dbc(dbc);
    let result = env.request_with_connection_then(
        dbc,
        move |connection_id| {
            request::Body::BrowseConnect(BrowseConnectRequest {
                connection_id,
                in_connection_string: request_string,
                auth,
            })
        },
        login_deadline,
        |reply| {
            if let response::Body::BrowseConnect(reply) = reply
                && reply.success
                && reply.complete
            {
                dbc.mark_connected();
                env.connection_connected_on(&session);
            }
        },
    );
    match result {
        Ok(response::Body::BrowseConnect(reply)) => match map_browse_connect_reply(dbc, &reply) {
            BrowseConnectOutcome::Complete {
                output,
                return_code,
            } => {
                if let Some(value) = recorded_pre_connect_autocommit(dbc) {
                    match replay_autocommit_after_connect(
                        dbc,
                        &env,
                        &session,
                        value,
                        login_deadline,
                    ) {
                        Ok(ReplayOutcome::Warning(records)) => {
                            let mut merged = dbc.diags().records();
                            merged.extend(records);
                            finish_session(dbc.diags(), &session, Ok(SqlOk::WithInfo(merged)));
                            return BrowseConnectOutcome::Complete {
                                output,
                                return_code: SQL_SUCCESS_WITH_INFO,
                            };
                        }
                        Ok(ReplayOutcome::Success) => {}
                        Ok(ReplayOutcome::FailedSilent(_)) => {
                            terminate_browse_binding(dbc);
                            return BrowseConnectOutcome::Failed;
                        }
                        Err(error) => {
                            finish_session(dbc.diags(), &session, Err(error));
                            terminate_browse_binding(dbc);
                            return BrowseConnectOutcome::Failed;
                        }
                    }
                }
                BrowseConnectOutcome::Complete {
                    output,
                    return_code,
                }
            }
            outcome => outcome,
        },
        Ok(_) => {
            dbc.diags()
                .unexpected_reply(SqlState::GeneralError, "browse_connect");
            terminate_browse_binding(dbc);
            BrowseConnectOutcome::Failed
        }
        Err(error) => {
            finish_dbc(
                dbc.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::UnableToConnect,
                    " during browse_connect",
                )),
            );
            terminate_browse_binding(dbc);
            BrowseConnectOutcome::Failed
        }
    }
}

/// Map a `BrowseConnectResponse` to diagnostics and an outcome.
fn map_browse_connect_reply(
    dbc: &Connection,
    reply: &BrowseConnectResponse,
) -> BrowseConnectOutcome {
    if !reply.success {
        let state: StateCode = if reply.sql_state.is_empty() {
            SqlState::GeneralError.into()
        } else {
            reply.sql_state.as_str().into()
        };
        let message = if reply.error_message.is_empty() {
            "The sidecar rejected the browse request"
        } else {
            reply.error_message.as_str()
        };
        dbc.diags().set_reply(
            &reply.diagnostics,
            DiagRecord::new(state, 0, message),
            SQL_ERROR,
        );
        terminate_browse_binding(dbc);
        return BrowseConnectOutcome::Failed;
    }

    let has_warning = !reply.diagnostics.is_empty()
        || !reply.sql_state.is_empty()
        || !reply.error_message.is_empty();
    if reply.complete {
        dbc.clear_browse_active();
        dbc.mark_ever_connected();
        let return_code = if has_warning {
            let state: StateCode = if reply.sql_state.is_empty() {
                SqlState::GeneralWarning.into()
            } else {
                reply.sql_state.as_str().into()
            };
            let message = if reply.error_message.is_empty() && reply.diagnostics.is_empty() {
                "The sidecar returned a warning"
            } else {
                reply.error_message.as_str()
            };
            dbc.diags().set_reply(
                &reply.diagnostics,
                DiagRecord::new(state, 0, message),
                SQL_SUCCESS_WITH_INFO,
            );
            SQL_SUCCESS_WITH_INFO
        } else {
            dbc.diags().clear();
            dbc.diags().record_return(SQL_SUCCESS);
            SQL_SUCCESS
        };
        return BrowseConnectOutcome::Complete {
            output: reply.out_connection_string.clone(),
            return_code,
        };
    }

    dbc.set_browse_active();
    if has_warning {
        let state: StateCode = if reply.sql_state.is_empty() {
            SqlState::GeneralWarning.into()
        } else {
            reply.sql_state.as_str().into()
        };
        let message = if reply.error_message.is_empty() && reply.diagnostics.is_empty() {
            "The sidecar returned a browse-time warning"
        } else {
            reply.error_message.as_str()
        };
        dbc.diags()
            .push_reply(&reply.diagnostics, DiagRecord::new(state, 0, message));
        dbc.diags().record_return(SQL_NEED_DATA);
    } else {
        dbc.diags().clear();
        dbc.diags().record_return(SQL_NEED_DATA);
    }
    BrowseConnectOutcome::NeedData(reply.out_connection_string.clone())
}

/// Terminate a browse sequence: release the sidecar binding and return the
/// connection to the unconnected state. Diagnostics are left untouched.
pub(in crate::odbc) fn terminate_browse_binding(dbc: &Connection) {
    let env = dbc.env().clone();
    let session = env.session_for_dbc(dbc);
    let connection_id = dbc.connection_id().get();
    dbc.clear_browse_active();
    if dbc.attributes().autocommit() != AutocommitMirror::Unknown {
        dbc.attributes().reset_autocommit();
    }
    dbc.set_connection_id(WireConnId::new(0));
    dbc.bind_session(None);
    dbc.clear_refresh_context();
    dbc.clear_dbms_cache();
    dbc.clear_pending_statement_frees();
    if connection_id != 0 && session.has_sidecar() {
        let _ = env.notify_on(
            &session,
            "free_connect",
            connection_id,
            |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
            Some(handles::TEARDOWN_TIMEOUT),
        );
    }
    if dbc.take_connected() {
        env.connection_disconnected_on(&session);
    }
}

/// As [`connect`], keeping the connect reply SQLSTATE and password capability
/// for the `28000` retry decision.
fn connect_attempt(
    dbc: &Connection,
    connection_string: &str,
    allow_interactive: bool,
) -> DriverConnectAttempt {
    record_connection_identity(dbc, connection_string);
    let location = resolve_connection_location(connection_string);
    if let Some(return_code) = connect_precheck_for_location(dbc, &location) {
        return DriverConnectAttempt::failed(return_code);
    }

    if connection_string.trim().is_empty() {
        dbc.diags().set(
            SqlState::UnableToConnect,
            0,
            "The connection string is empty",
        );
        return DriverConnectAttempt::failed(SQL_ERROR);
    }

    let completed = super::setup_glue::resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    if completed.is_some() {
        update_server_name(dbc, forwarded);
    }
    let login_deadline = dbc.attributes().login_timeout();
    let attempt =
        connect_forwarded_attempt(dbc, forwarded, allow_interactive, login_deadline, false);
    DriverConnectAttempt {
        return_code: attempt.return_code,
        completed,
        reply_state: attempt.reply_state,
        password_capable: attempt.password_capable,
    }
}

/// Resolve a connection string's driver key to a registry location.
///
/// An explicit `DRIVER=` is presence-based: a blank value suppresses the DSN
/// lookup and falls back to the default key. Otherwise a named DSN's `Driver=`
/// value selects the key. An unparseable string, missing DSN, or registry read
/// error yields no identifier (the default key).
pub(crate) fn resolve_connection_location(connection_string: &str) -> RegistryLocation {
    RegistryLocation::for_connection(connection_driver_identifier(connection_string).as_deref())
}

/// The driver identifier a connection string names, if any.
fn connection_driver_identifier(connection_string: &str) -> Option<String> {
    let parsed = ConnectionString::parse(connection_string).ok()?;
    if let Some(explicit) = parsed.get("DRIVER") {
        return select_driver_identifier(Some(explicit), None).map(str::to_owned);
    }
    let name = parsed.dsn_name().filter(|name| !name.trim().is_empty())?;
    let driver = super::setup_glue::dsn_driver_identifier(name)?;
    select_driver_identifier(None, Some(driver.as_str())).map(str::to_owned)
}

/// Record the connection identity (`SQL_DIAG_CONNECTION_NAME` and
/// `SQL_DIAG_SERVER_NAME`) from a driver-connect connection string.
///
/// The connection name is the non-empty `DSN` value, else the fail-closed
/// redacted input string (an empty input stays empty). The server name is the
/// non-empty `Server` value, else empty. The redactor uses the resolved
/// driver's setup schema when available and `None` otherwise.
pub(in crate::odbc) fn record_connection_identity(dbc: &Connection, connection_string: &str) {
    let parsed = ConnectionString::parse_lenient(connection_string);
    let name = match parsed.get("DSN").filter(|value| !value.is_empty()) {
        Some(dsn) => dsn.to_owned(),
        None if connection_string.is_empty() => String::new(),
        None => {
            let driver = parsed.get("DRIVER").map(str::to_owned);
            let schema = crate::config::setup_schema_for_driver(driver.as_deref());
            auth::trace_redact_connection_string(connection_string, schema.as_ref())
        }
    };
    let server_name = parsed
        .get("Server")
        .filter(|value| !value.is_empty())
        .unwrap_or("")
        .to_owned();
    dbc.set_connection_identity(name, server_name);
}

/// Update the recorded server name from a resolved or forwarded connection
/// string. The explicit `Server` value wins over the DSN configuration because
/// `ConnectionString::merge` replaces the matching key.
pub(in crate::odbc) fn update_server_name(dbc: &Connection, connection_string: &str) {
    let parsed = ConnectionString::parse_lenient(connection_string);
    let server_name = parsed
        .get("Server")
        .filter(|value| !value.is_empty())
        .unwrap_or("")
        .to_owned();
    dbc.set_server_name(server_name);
}

/// [`connect_precheck_error_for_location`] posting its diagnostic.
pub(super) fn connect_precheck_for_location(
    dbc: &Connection,
    location: &RegistryLocation,
) -> Option<SQLRETURN> {
    let error = connect_precheck_error_for_location(dbc, location)?;
    dbc.diags()
        .set(error.state, error.native, error.message.as_ref());
    Some(SQL_ERROR)
}

/// Precheck for a resolved driver-key location.
pub(super) fn connect_precheck_error_for_location(
    dbc: &Connection,
    location: &RegistryLocation,
) -> Option<OdbcError> {
    if location.is_default()
        && let Some(failure) = dbc.env().config_failure()
    {
        return Some(OdbcError::new(
            SqlState::from_code(failure.sql_state).unwrap_or(SqlState::GeneralError),
            0,
            failure.message,
        ));
    }
    if dbc.is_connected() {
        return Some(OdbcError::new(
            SqlState::ConnectionNameInUse,
            0,
            "Connection name in use: the connection is already open",
        ));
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
    id: DbcId,
    armed: bool,
}

impl DbcRollback {
    fn new(id: DbcId) -> Self {
        Self { id, armed: true }
    }

    fn commit(&mut self) {
        self.armed = false;
    }
}

impl Drop for DbcRollback {
    fn drop(&mut self) {
        if self.armed {
            let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(self.id.get()));
        }
    }
}

/// A newly allocated connection handle, its resolved object, and its outcome.
pub(crate) struct AllocatedConnection {
    pub(crate) id: DbcId,
    pub(crate) dbc: Arc<Connection>,
    pub(crate) outcome: SqlOk,
}

/// Build the allocated-connection context from the environment's child map.
fn allocated_connection(
    env: &handles::Environment,
    id: DbcId,
    outcome: SqlOk,
) -> Result<AllocatedConnection, AllocConnectError> {
    let dbc = handles::lock(env.connections())
        .get(&id.get())
        .cloned()
        .and_then(|weak| weak.upgrade())
        .ok_or(AllocConnectError::InvalidHandle)?;
    Ok(AllocatedConnection { id, dbc, outcome })
}

/// A connection-allocation failure.
pub(crate) enum AllocConnectError {
    /// The parent handle was not available (`SQL_INVALID_HANDLE`).
    InvalidHandle,
    /// The sidecar rejected the allocation; map the reply at the FFI edge.
    Reply(Box<OperationResponse>),
    /// A host-side failure with a typed diagnostic.
    Failed(OdbcError),
}

/// Post an allocation failure's diagnostic and return its ODBC code.
pub(in crate::odbc) fn finish_alloc_connect_error(
    env: &handles::Environment,
    error: AllocConnectError,
) -> SQLRETURN {
    match error {
        AllocConnectError::InvalidHandle => SQL_INVALID_HANDLE,
        AllocConnectError::Reply(operation) => handle_operation(env.diags(), &operation),
        AllocConnectError::Failed(error) => finish(env.diags(), env, Err(error)),
    }
}

/// Allocate a connection under `env` exactly as `SQLAllocHandle(SQL_HANDLE_DBC)`
/// does, including its diagnostics and return codes.
///
/// A configuration-failed environment is host-only and allocates a DBC with a
/// zero connection id; the connect path reports the stored failure. On success
/// the outcome is the reply's ODBC return (`SQL_SUCCESS` or
/// `SQL_SUCCESS_WITH_INFO`). On failure the caller posts the diagnostic through
/// [`finish_alloc_connect_error`].
pub(crate) fn alloc_connect(
    env_id: EnvId,
    env: &handles::Environment,
) -> Result<AllocatedConnection, AllocConnectError> {
    alloc_connect_with_deadline(env_id, env, Some(env_handshake_deadline()))
}

/// [`alloc_connect`] bounded by a caller-supplied deadline.
///
/// The setup enumeration probe passes its one shared budget here so a hung
/// `alloc_connect` cannot outlive the probe; the regular `SQLAllocHandle`
/// path keeps the fixed handshake deadline.
pub(crate) fn alloc_connect_with_deadline(
    env_id: EnvId,
    env: &handles::Environment,
    deadline: Option<Duration>,
) -> Result<AllocatedConnection, AllocConnectError> {
    env.diags().clear();
    if env.config_failure().is_some() {
        return match handles::alloc_dbc(env_id, WireConnId::new(0)) {
            Some(id) => {
                let mut rollback = DbcRollback::new(id);
                #[cfg(test)]
                if panic_after_alloc_dbc() {
                    panic!("test panic after dbc allocation");
                }
                rollback.commit();
                allocated_connection(env, id, SqlOk::Success)
            }
            None => Err(AllocConnectError::InvalidHandle),
        };
    }
    match env.request(
        request::Body::AllocConnect(AllocConnectRequest {}),
        deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            if operation.connection_id == 0 {
                return Err(AllocConnectError::Failed(OdbcError::new(
                    SqlState::UnableToConnect,
                    0,
                    "The sidecar returned an invalid connection id (0)",
                )));
            }
            match handles::alloc_dbc(env_id, WireConnId::from(operation.connection_id)) {
                Some(id) => {
                    let mut rollback = DbcRollback::new(id);
                    #[cfg(test)]
                    if panic_after_alloc_dbc() {
                        panic!("test panic after dbc allocation");
                    }
                    let return_code = handle_operation(env.diags(), &operation);
                    let outcome = if return_code == SQL_SUCCESS_WITH_INFO {
                        SqlOk::WithInfo(env.diags().records())
                    } else {
                        SqlOk::Success
                    };
                    rollback.commit();
                    allocated_connection(env, id, outcome)
                }
                None => Err(AllocConnectError::InvalidHandle),
            }
        }
        Ok(response::Body::Operation(operation)) => {
            Err(AllocConnectError::Reply(Box::new(operation)))
        }
        Ok(_) => Err(AllocConnectError::Failed(OdbcError::new(
            SqlState::UnableToConnect,
            0,
            unexpected_reply_message("alloc_connect"),
        ))),
        Err(error) => {
            // An auth rejection during connect is `08001`, not `08S01`.
            let sql_state = if error.is_server_failure() {
                SqlState::GeneralError
            } else {
                SqlState::UnableToConnect
            };
            let fate = if error.transport_applied_fate() {
                Fate::None
            } else {
                Fate::ShutdownTransport
            };
            let message = sidecar_communication_message("", &error);
            Err(AllocConnectError::Failed(OdbcError {
                state: sql_state,
                native: 0,
                message: Cow::Owned(message),
                source: Some(Box::new(error)),
                fate,
                records: None,
            }))
        }
    }
}

/// The structured result of one `connect` exchange.
struct ConnectAttemptState {
    return_code: SQLRETURN,
    reply_state: Option<String>,
    password_capable: bool,
}

impl ConnectAttemptState {
    fn failed(return_code: SQLRETURN) -> Self {
        Self {
            return_code,
            reply_state: None,
            password_capable: false,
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
    let login_deadline = dbc.attributes().login_timeout();
    connect_forwarded_with_deadline(dbc, forwarded, allow_interactive, login_deadline)
}

/// Retry after a prompted `28000`: force a fresh sidecar binding so
/// `bind_connection` and `replay_pre_connect_attributes` run again.
fn connect_forwarded_rebinding(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
) -> SQLRETURN {
    let login_deadline = dbc.attributes().login_timeout();
    connect_forwarded_attempt(dbc, forwarded, allow_interactive, login_deadline, true).return_code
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
    connect_forwarded_attempt(dbc, forwarded, allow_interactive, login_deadline, false).return_code
}

fn connect_forwarded_attempt(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
    login_deadline: Option<Duration>,
    force_rebind: bool,
) -> ConnectAttemptState {
    // A connect attempt starts from the autocommit-ON mirror; only a
    // successful replay can move it, and a failed connect resets it to On
    // unless the replay outcome was unknown (ADR 0036).
    dbc.attributes().reset_autocommit();
    let result = connect_forwarded_inner(
        dbc,
        forwarded,
        allow_interactive,
        login_deadline,
        force_rebind,
    );
    if !matches!(result.return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO)
        && dbc.attributes().autocommit() != AutocommitMirror::Unknown
    {
        dbc.attributes().reset_autocommit();
    }
    result
}

fn connect_target_session(dbc: &Connection, forwarded: &str) -> Arc<Session> {
    let env = dbc.env();
    let location = resolve_connection_location(forwarded);
    if location.is_default() {
        env.default_session()
    } else {
        env.session_by_location(location.key())
            .unwrap_or_else(|| env.session_for_dbc(dbc))
    }
}

fn connect_forwarded_inner(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
    login_deadline: Option<Duration>,
    force_rebind: bool,
) -> ConnectAttemptState {
    match connect_forwarded_inner_result(
        dbc,
        forwarded,
        allow_interactive,
        login_deadline,
        force_rebind,
    ) {
        Ok(result) => result,
        Err(error) => {
            let target_session = connect_target_session(dbc, forwarded);
            let return_code = finish_session(dbc.diags(), &target_session, Err(error));
            ConnectAttemptState::failed(return_code)
        }
    }
}

fn connect_forwarded_inner_result(
    dbc: &Connection,
    forwarded: &str,
    allow_interactive: bool,
    login_deadline: Option<Duration>,
    force_rebind: bool,
) -> Result<ConnectAttemptState, OdbcError> {
    let env = dbc.env().clone();
    let location = resolve_connection_location(forwarded);
    let target_session = session_for_connect(&env, &location)?;
    // An idle-closed channel is reopened before its capability bits are read
    // and before the connect frames are sent. A failed reopen is the
    // establish-time classification on this entrypoint.
    ensure_connect_sidecar(&env, &target_session, login_deadline)?;
    if dbc.connect_cancel().is_cancelled() {
        return Err(OdbcError::new(
            SqlState::OperationCanceled,
            0,
            "Operation canceled",
        ));
    }
    let current_session = env.session_for_dbc(dbc);
    let reusing_binding = !force_rebind
        && Arc::ptr_eq(&current_session, &target_session)
        && dbc.connection_id().get() != 0;
    let mut pre_connect_warnings = Vec::new();
    if !reusing_binding {
        match bind_connection(dbc, &env, &target_session, login_deadline)? {
            BindOutcome::Bound(warnings) => pre_connect_warnings = warnings,
            BindOutcome::FailedSilent(return_code, warnings) => {
                post_replay_warnings(dbc, warnings);
                return Ok(ConnectAttemptState::failed(return_code));
            }
        }
    }
    let capabilities = target_session.auth_capabilities();
    dbc.clear_oauth2_cache_key();
    dbc.clear_refresh_context();
    // A DBC cancel signals this window; the host-side consent and token waits
    // observe it, and it is re-checked before every pre-connect frame
    // (ADR 0009 decision 11).
    let cancel = dbc.connect_cancel();

    // An unparseable connection string is inferred as anonymous; it carries no
    // family the host can infer, sends no auth material, and its lenient wire
    // string is still redacted by `wire_connection_string`.
    let parsed = ConnectionString::parse(forwarded).ok();
    let dialect_override = match sql_dialect_override(parsed.as_ref()) {
        Ok(dialect) => dialect,
        Err(error) => {
            return Err(OdbcError::new(
                SqlState::DriverDoesNotSupportFunction,
                0,
                error.to_string(),
            ));
        }
    };
    let inferred = match parsed.as_ref() {
        Some(connection_string) => auth::infer_family(connection_string)?,
        None => auth::Family::Anonymous,
    };

    let input = ConnectAuthInput {
        forwarded,
        inferred,
    };
    let selection =
        resolve_auth_selection(dbc, &env, capabilities, &input, login_deadline, cancel)?;
    let password_capable = is_password_capable_family(inferred)
        && matches!(
            &selection,
            auth::Selection::Family(family) if is_password_capable_family(*family)
        );
    let connect_auth = build_connect_auth(
        dbc,
        capabilities,
        selection,
        parsed.as_ref(),
        allow_interactive,
    )?;

    // A cancel during the host-side consent or token wait abandons the connect
    // here: no `connect` request is sent (ADR 0009 decision 11).
    if cancel.is_cancelled() {
        return Err(OdbcError::new(
            SqlState::OperationCanceled,
            0,
            "Operation canceled",
        ));
    }

    let sent = send_connect(
        dbc,
        &env,
        forwarded,
        connect_auth,
        login_deadline,
        dialect_override,
        pre_connect_warnings,
    );
    Ok(ConnectAttemptState {
        return_code: sent.return_code,
        reply_state: sent.reply_state,
        password_capable,
    })
}

fn is_password_capable_family(family: auth::Family) -> bool {
    matches!(
        family,
        auth::Family::Basic | auth::Family::UidOnly | auth::Family::Anonymous
    )
}

/// Read and validate the `SqlDialect` connection-string/DSN override.
///
/// An absent, empty, or whitespace-only value means "no override" (the
/// driver-key default). An unknown non-empty value is
/// `ConfigError::InvalidSqlDialect`.
fn sql_dialect_override(
    parsed: Option<&ConnectionString>,
) -> Result<Option<SqlDialect>, ConfigError> {
    let Some(raw) = parsed.and_then(|string| string.get("SqlDialect")) else {
        return Ok(None);
    };
    let trimmed = raw.trim_matches(|ch: char| ch.is_ascii_whitespace());
    if trimmed.is_empty() {
        return Ok(None);
    }
    SqlDialect::parse(trimmed)
        .map(Some)
        .ok_or_else(|| ConfigError::InvalidSqlDialect {
            value: trimmed.to_owned(),
        })
}

/// A host-side `diags().set` failure carried as a typed error until the
/// caller's `finish*` posts it.
fn host_error(state: &str, message: impl Into<String>) -> OdbcError {
    let message = message.into();
    let record = DiagRecord::new(state, 0, message.clone());
    OdbcError::new(
        SqlState::from_code(state).unwrap_or(SqlState::GeneralError),
        0,
        message,
    )
    .with_records(ErrorRecords::ErrorReply(vec![record]))
}

/// Build an `OdbcError` that posts a sidecar reply's diagnostics and fallback
/// record exactly like `DiagSink::set_reply(..., SQL_ERROR)`.
fn sidecar_reply_error(state: &str, message: &str, diagnostics: &[Diagnostic]) -> OdbcError {
    let state = if state.is_empty() { "HY000" } else { state };
    let records = if diagnostics.is_empty() {
        let mut fallback = DiagRecord::new(state, 0, message);
        fallback.origin = DiagOrigin::Sidecar;
        ErrorRecords::ErrorReply(vec![fallback])
    } else {
        ErrorRecords::Reply(diagnostics.iter().map(DiagRecord::from_reply).collect())
    };
    OdbcError::new(
        SqlState::from_code(state).unwrap_or(SqlState::GeneralError),
        0,
        message.to_owned(),
    )
    .with_records(records)
}

/// Convert a rejected `StatusReply` into its typed error without posting.
fn reply_failure<R: StatusReply>(reply: &R) -> OdbcError {
    let message = if reply.message().is_empty() {
        R::REJECTED
    } else {
        reply.message()
    };
    sidecar_reply_error(reply.sql_state(), message, reply.diagnostics())
}

/// The diagnostic records a `SUCCESS_WITH_INFO` reply posts without posting.
fn reply_warning_records<R: StatusReply>(reply: &R) -> Vec<DiagRecord> {
    if reply.diagnostics().is_empty() {
        let state: StateCode = if reply.sql_state().is_empty() {
            SqlState::GeneralWarning.into()
        } else {
            reply.sql_state().into()
        };
        vec![reply_warning_fallback(state, reply.message())]
    } else {
        reply
            .diagnostics()
            .iter()
            .map(DiagRecord::from_reply)
            .collect()
    }
}

/// Append the pre-connect replay warnings collected before a silent binding
/// failure, preserving earlier records and the base `handle_operation` outcome
/// (`SQL_SUCCESS_WITH_INFO` with the returned code still `SQL_ERROR`).
fn post_replay_warnings(dbc: &Connection, warnings: Vec<DiagRecord>) {
    if warnings.is_empty() {
        return;
    }
    let mut records = dbc.diags().records();
    records.extend(warnings);
    dbc.diags().set_records(records, SQL_SUCCESS_WITH_INFO);
}

enum ReplyOutcome {
    Success,
    Warning(Vec<DiagRecord>),
    NoData,
    Failure(OdbcError),
}

/// The return-code and diagnostic classification of `map_reply`, without
/// touching a diagnostic sink.
fn classify_reply<R: StatusReply>(reply: &R) -> ReplyOutcome {
    match reply.status() {
        OperationStatus::Success => ReplyOutcome::Success,
        OperationStatus::SuccessWithInfo => ReplyOutcome::Warning(reply_warning_records(reply)),
        OperationStatus::NoData => ReplyOutcome::NoData,
        OperationStatus::Error => ReplyOutcome::Failure(reply_failure(reply)),
        OperationStatus::Unspecified => {
            if reply.success() {
                ReplyOutcome::Success
            } else {
                ReplyOutcome::Failure(reply_failure(reply))
            }
        }
    }
}

/// A `bind_connection` success with the pre-connect replay warnings, or a
/// silent failure that returns `return_code` with the warnings collected so
/// far (posted by the caller without clearing earlier records).
enum BindOutcome {
    Bound(Vec<DiagRecord>),
    FailedSilent(SQLRETURN, Vec<DiagRecord>),
}

enum PreConnectOutcome {
    Done(Vec<DiagRecord>),
    FailedSilent(SQLRETURN, Vec<DiagRecord>),
}

enum ReplayOutcome {
    Success,
    Warning(Vec<DiagRecord>),
    FailedSilent(SQLRETURN),
}

/// The `post_info_error` mapping as a typed error, without posting or
/// shutting the session down.
fn info_error_to_odbc(error: info::InfoError) -> OdbcError {
    match error {
        info::InfoError::Unsupported => OdbcError::new(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented",
        ),
        info::InfoError::Reserved => OdbcError::new(
            SqlState::InvalidInformationType,
            0,
            "Information type out of range for the supported ODBC version",
        ),
        info::InfoError::NoEnvironment => OdbcError::new(
            SqlState::CommunicationLinkFailure,
            0,
            "The environment is not available",
        ),
        info::InfoError::Sidecar {
            state,
            message,
            diagnostics,
        } => {
            let state = if state.is_empty() { "HY000" } else { &state };
            let message = if message.is_empty() {
                "The sidecar rejected the information request"
            } else {
                &message
            };
            sidecar_reply_error(state, message, &diagnostics)
        }
        info::InfoError::Malformed => OdbcError::new(
            SqlState::GeneralError,
            0,
            "The sidecar returned a malformed information response",
        ),
        info::InfoError::Transport(error) => {
            let state = if error.is_server_failure() {
                SqlState::GeneralError
            } else if matches!(error, IpcError::Timeout { .. }) {
                SqlState::ConnectionTimeoutExpired
            } else {
                SqlState::CommunicationLinkFailure
            };
            let fate = if error.transport_applied_fate() {
                Fate::None
            } else {
                Fate::ShutdownTransport
            };
            let message = sidecar_communication_message("", &error);
            let mut odbc = OdbcError::new(state, 0, message);
            odbc.source = Some(Box::new(error));
            odbc.fate = fate;
            odbc
        }
    }
}

/// Get or establish the session a resolved driver-key location names.
fn session_for_connect(
    env: &handles::Environment,
    location: &RegistryLocation,
) -> Result<Arc<Session>, OdbcError> {
    if location.is_default() {
        let session = env.default_session();
        if let Some(failure) = session.config_failure() {
            return Err(host_error(failure.sql_state, failure.message));
        }
        return Ok(session);
    }
    match env.session_for_location(location) {
        Ok(session) => Ok(session),
        Err(SessionEstablishError::Config(failure)) => {
            Err(host_error(failure.sql_state, failure.message))
        }
        Err(SessionEstablishError::Establish(error)) => {
            let (state, message) = match error {
                EstablishFailure::Transport(error) => {
                    ("08001", format!("Cannot connect to the sidecar: {error}"))
                }
                EstablishFailure::Timeout(message) => ("08001", message),
                EstablishFailure::Server(message) => ("HY000", message),
                EstablishFailure::Rejected(message) => ("08001", message),
                EstablishFailure::Launch(error) => {
                    ("08001", format!("Cannot launch the sidecar: {error}"))
                }
            };
            Err(host_error(state, message))
        }
    }
}

/// Bind `dbc` to `session`'s sidecar connection: `alloc_connect` on the
/// resolved session, release the previous connection object best-effort, clear
/// the DBMS cache, and replay recorded pre-connect forwarded attributes in
/// order. A failed `alloc_connect` leaves the previous binding untouched.
fn bind_connection(
    dbc: &Connection,
    env: &handles::Environment,
    session: &Arc<Session>,
    login_deadline: Option<Duration>,
) -> Result<BindOutcome, OdbcError> {
    match env.request_on(
        session,
        request::Body::AllocConnect(AllocConnectRequest {}),
        login_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            if operation.connection_id == 0 {
                return Err(OdbcError::new(
                    SqlState::UnableToConnect,
                    0,
                    "The sidecar returned an invalid connection id (0)",
                ));
            }
            let old_session = env.session_for_dbc(dbc);
            let old_id = dbc.connection_id().get();
            dbc.bind_session(Some(Arc::clone(session)));
            dbc.set_connection_id(WireConnId::from(operation.connection_id));
            dbc.clear_dbms_cache();
            dbc.clear_pending_statement_frees();
            if old_id != 0 && old_session.has_sidecar() {
                let _ = env.notify_on(
                    &old_session,
                    "free_connect",
                    old_id,
                    |connection_id| {
                        request::Body::FreeConnect(FreeConnectRequest { connection_id })
                    },
                    Some(handles::TEARDOWN_TIMEOUT),
                );
            }
            match replay_pre_connect_attributes(dbc, env, session, login_deadline)? {
                PreConnectOutcome::Done(warnings) => Ok(BindOutcome::Bound(warnings)),
                PreConnectOutcome::FailedSilent(return_code, warnings) => {
                    Ok(BindOutcome::FailedSilent(return_code, warnings))
                }
            }
        }
        Ok(response::Body::Operation(operation)) => match classify_reply(&operation) {
            ReplyOutcome::Failure(error) => Err(error),
            ReplyOutcome::NoData => Ok(BindOutcome::FailedSilent(SQL_NO_DATA, Vec::new())),
            ReplyOutcome::Success | ReplyOutcome::Warning(_) => {
                Ok(BindOutcome::FailedSilent(SQL_ERROR, Vec::new()))
            }
        },
        Ok(_) => Err(OdbcError::new(
            SqlState::UnableToConnect,
            0,
            unexpected_reply_message("alloc_connect"),
        )),
        Err(error) => {
            // An auth rejection during connect is `08001`, not `08S01`.
            let sql_state = if error.is_server_failure() {
                SqlState::GeneralError
            } else {
                SqlState::UnableToConnect
            };
            let fate = if error.transport_applied_fate() {
                Fate::None
            } else {
                Fate::ShutdownTransport
            };
            let message = sidecar_communication_message("", &error);
            let mut odbc = OdbcError::new(sql_state, 0, message);
            odbc.source = Some(Box::new(error));
            odbc.fate = fate;
            Err(odbc)
        }
    }
}

/// Replay the recorded pre-connect forwarded sets in order on the bound
/// connection object. A rejection fails the connect with the reply's SQLSTATE.
fn replay_pre_connect_attributes(
    dbc: &Connection,
    env: &handles::Environment,
    session: &Arc<Session>,
    login_deadline: Option<Duration>,
) -> Result<PreConnectOutcome, OdbcError> {
    let mut warnings = Vec::new();
    for (attribute, value) in dbc.pre_connect_attributes() {
        // `SQL_ATTR_AUTOCOMMIT` is replayed after a successful connect, once
        // the sidecar's `SQL_TXN_CAPABLE` decides whether manual commit exists
        // (ADR 0036).
        if attribute == SQL_ATTR_AUTOCOMMIT {
            continue;
        }
        let reply = env.request_with_connection_then_on(
            session,
            dbc,
            |connection_id| {
                request::Body::SetAttribute(SetAttributeRequest {
                    scope: AttributeScope::Connection as i32,
                    connection_id,
                    statement_id: 0,
                    attribute,
                    value: Some(value),
                })
            },
            login_deadline,
            |_| {},
        );
        match reply {
            Ok(response::Body::Attribute(attribute_reply)) => {
                match classify_reply(&attribute_reply) {
                    ReplyOutcome::Success => {}
                    ReplyOutcome::Warning(records) => warnings.extend(records),
                    ReplyOutcome::NoData => {
                        return Err(OdbcError::new(
                            SqlState::GeneralError,
                            0,
                            "The sidecar rejected a replayed attribute",
                        ));
                    }
                    ReplyOutcome::Failure(error) => return Err(error),
                }
            }
            Ok(response::Body::Operation(operation)) => match classify_reply(&operation) {
                ReplyOutcome::Success => {}
                ReplyOutcome::Warning(records) => warnings.extend(records),
                ReplyOutcome::NoData => {
                    return Ok(PreConnectOutcome::FailedSilent(SQL_ERROR, warnings));
                }
                ReplyOutcome::Failure(error) => return Err(error),
            },
            Ok(_) => {
                return Err(OdbcError::new(
                    SqlState::GeneralError,
                    0,
                    unexpected_reply_message("set_attribute"),
                ));
            }
            Err(error) => {
                return Err(request_failure(
                    error,
                    SqlState::ConnectionTimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                ));
            }
        }
    }
    Ok(PreConnectOutcome::Done(warnings))
}

/// The recorded pre-connect `SQL_ATTR_AUTOCOMMIT` value, if any.
fn recorded_pre_connect_autocommit(dbc: &Connection) -> Option<isize> {
    dbc.pre_connect_attributes()
        .into_iter()
        .find_map(|(attribute, value)| {
            if attribute != SQL_ATTR_AUTOCOMMIT {
                return None;
            }
            match value {
                set_attribute_request::Value::Integer(raw) => Some(raw as isize),
                _ => None,
            }
        })
}

/// Replay the recorded pre-connect `SQL_ATTR_AUTOCOMMIT` after a successful
/// connect, under the sidecar's `SQL_TXN_CAPABLE` gate (ADR 0036).
///
/// `Ok(ReplayOutcome::Warning)` means a warning should be posted,
/// `Ok(ReplayOutcome::Success)` a clean success. On `Err` the caller posts the
/// error and tears the connection down.
fn replay_autocommit_after_connect(
    dbc: &Connection,
    env: &handles::Environment,
    session: &Arc<Session>,
    value: isize,
    login_deadline: Option<Duration>,
) -> Result<ReplayOutcome, OdbcError> {
    match info::txn_capable_value(dbc) {
        Ok(SQL_TC_NONE) => {
            dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_ON);
            Ok(ReplayOutcome::Success)
        }
        Ok(_) => {
            let reply = env.request_with_connection_then_on(
                session,
                dbc,
                |connection_id| {
                    request::Body::SetAttribute(SetAttributeRequest {
                        scope: AttributeScope::Connection as i32,
                        connection_id,
                        statement_id: 0,
                        attribute: SQL_ATTR_AUTOCOMMIT,
                        value: Some(set_attribute_request::Value::Integer(value as u64)),
                    })
                },
                login_deadline,
                |_| {},
            );
            match reply {
                Ok(response::Body::Attribute(attribute_reply)) => {
                    match classify_reply(&attribute_reply) {
                        ReplyOutcome::Success => {
                            dbc.attributes().record_autocommit(value);
                            Ok(ReplayOutcome::Success)
                        }
                        ReplyOutcome::Warning(records) => {
                            dbc.attributes().record_autocommit(value);
                            Ok(ReplayOutcome::Warning(records))
                        }
                        ReplyOutcome::NoData => Err(OdbcError::new(
                            SqlState::GeneralError,
                            0,
                            "The sidecar rejected a replayed attribute",
                        )),
                        ReplyOutcome::Failure(error) => Err(error),
                    }
                }
                Ok(response::Body::Operation(operation)) => match classify_reply(&operation) {
                    ReplyOutcome::Success => {
                        dbc.attributes().record_autocommit(value);
                        Ok(ReplayOutcome::Success)
                    }
                    ReplyOutcome::Warning(records) => {
                        dbc.attributes().record_autocommit(value);
                        Ok(ReplayOutcome::Warning(records))
                    }
                    ReplyOutcome::NoData => Ok(ReplayOutcome::FailedSilent(SQL_ERROR)),
                    ReplyOutcome::Failure(error) => Err(error),
                },
                Ok(_) => {
                    dbc.attributes().record_autocommit_unknown();
                    Err(OdbcError::new(
                        SqlState::GeneralError,
                        0,
                        unexpected_reply_message("set_attribute"),
                    ))
                }
                Err(error) => {
                    dbc.attributes().record_autocommit_unknown();
                    Err(request_failure(
                        error,
                        SqlState::ConnectionTimeoutExpired,
                        SqlState::CommunicationLinkFailure,
                        "",
                    ))
                }
            }
        }
        Err(error) => Err(info_error_to_odbc(error)),
    }
}

/// Reopen an idle-closed sidecar channel before the connect frames.
fn ensure_connect_sidecar(
    env: &handles::Environment,
    session: &Arc<Session>,
    login_deadline: Option<Duration>,
) -> Result<(), OdbcError> {
    if let Err(error) = env.ensure_sidecar_on(session, login_deadline) {
        // A relaunch that failed because its launch configuration is unusable
        // (the executable vanished or is no longer startable) is the stored
        // decision-4 `IM001`, never the transport `08001`. A genuine transport
        // re-establish failure has no stored config failure and keeps `08001`.
        if matches!(error, IpcError::Reestablish(_))
            && let Some(failure) = session.config_failure()
        {
            return Err(host_error(failure.sql_state, failure.message));
        }
        return Err(request_failure(
            error,
            SqlState::UnableToConnect,
            SqlState::UnableToConnect,
            "",
        ));
    }
    Ok(())
}

/// The parsed connection-string views used to resolve the connect auth family.
struct ConnectAuthInput<'a> {
    forwarded: &'a str,
    inferred: auth::Family,
}

/// Resolve the connect auth selection, running the `auth_config` exchange when
/// the sidecar advertises it.
fn resolve_auth_selection(
    dbc: &Connection,
    env: &handles::Environment,
    capabilities: auth::AuthCapabilities,
    input: &ConnectAuthInput<'_>,
    login_deadline: Option<Duration>,
    cancel: &ConnectCancel,
) -> Result<auth::Selection, OdbcError> {
    let mut selection = auth::Selection::Family(input.inferred);
    if !capabilities.sends_auth_config() {
        return Ok(selection);
    }
    if cancel.is_cancelled() {
        return Err(OdbcError::new(
            SqlState::OperationCanceled,
            0,
            "Operation canceled",
        ));
    }
    let wire_string = auth::wire_connection_string(input.forwarded);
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
                return Err(sidecar_reply_error(state, message, &reply.diagnostics));
            }
            selection = auth::merge_selection(input.inferred, &reply)?;
        }
        Ok(response::Body::Operation(operation)) if operation.sql_state == "HY008" => {
            // A sidecar cancel can answer an in-flight auth_config with the
            // generic operation shape; the connect's own HY008 stands.
            let message = if operation.error_message.is_empty() {
                "Operation canceled".to_owned()
            } else {
                operation.error_message
            };
            return Err(OdbcError::new(SqlState::OperationCanceled, 0, message));
        }
        Ok(_) => {
            return Err(OdbcError::new(
                SqlState::GeneralError,
                0,
                unexpected_reply_message("auth_config"),
            ));
        }
        Err(error) => {
            return Err(request_failure(
                error,
                SqlState::TimeoutExpired,
                SqlState::UnableToConnect,
                " during auth_config",
            ));
        }
    }
    Ok(selection)
}

/// The connect auth material and its cache/refresh state.
type ConnectAuth = (
    Option<AuthMaterial>,
    Option<CacheKey>,
    Option<auth::RefreshContext>,
);

/// Build the connect auth material and its cache/refresh state.
fn build_connect_auth(
    dbc: &Connection,
    capabilities: auth::AuthCapabilities,
    selection: auth::Selection,
    parsed: Option<&ConnectionString>,
    allow_interactive: bool,
) -> Result<ConnectAuth, OdbcError> {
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
                    return Err(OdbcError::new(
                        SqlState::DriverDoesNotSupportFunction,
                        0,
                        format!(
                            "The sidecar does not support {} authentication",
                            family.name()
                        ),
                    ));
                }
                None
            } else if family == auth::Family::Integrated {
                // The completion mode is the whole policy: the sidecar owns the
                // SSPI exchange and the identity (ADR 0011 decisions 2 and 5).
                Some(auth::integrated_material(allow_interactive))
            } else {
                match parsed {
                    Some(connection_string) => {
                        Some(auth::build_validated_material(family, connection_string)?)
                    }
                    None => None,
                }
            }
        }
        auth::Selection::OAuth2Acquire(provider) => {
            if !capabilities.sends_connect_auth() || !capabilities.sends_auth_config() {
                return Err(OdbcError::new(
                    SqlState::DriverDoesNotSupportFunction,
                    0,
                    "The sidecar does not support OAuth2 authentication",
                ));
            }
            let cancel = dbc.connect_cancel();
            let (material, key, context) =
                acquire_oauth2(dbc, parsed, &provider, allow_interactive, cancel)?;
            cache_key = key;
            refresh_context = Some(context);
            Some(material)
        }
    };
    Ok((auth, cache_key, refresh_context))
}

struct SendConnectResult {
    return_code: SQLRETURN,
    reply_state: Option<String>,
}

/// Send the `connect` request and record the connected and auth state.
fn send_connect(
    dbc: &Connection,
    env: &handles::Environment,
    forwarded: &str,
    connect_auth: ConnectAuth,
    login_deadline: Option<Duration>,
    dialect_override: Option<SqlDialect>,
    pre_connect_warnings: Vec<DiagRecord>,
) -> SendConnectResult {
    let (auth, cache_key, refresh_context) = connect_auth;
    let wire_string = auth::wire_connection_string(forwarded);
    let session = env.session_for_dbc(dbc);
    if !pre_connect_warnings.is_empty() {
        let mut records = dbc.diags().records();
        records.extend(pre_connect_warnings);
        finish_dbc(dbc.diags(), env, dbc, Ok(SqlOk::WithInfo(records)));
    }
    let normalizer = dialect_override.map(|dialect| Arc::new(Normalizer::for_dialect(dialect)));
    let refresh_context = refresh_context.map(Arc::new);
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
            // Record the completed connect state before the request slot is
            // released, so the idle thread cannot close the channel between a
            // successful connect and this transition, and a reader observes
            // the normalizer, OAuth2 cache key, and refresh context atomically
            // with `connected`.
            if let response::Body::Operation(operation) = reply
                && operation_succeeded(operation)
            {
                dbc.complete_connect(normalizer, cache_key, refresh_context);
                env.connection_connected_on(&session);
            }
        },
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            let mut return_code = handle_operation(dbc.diags(), &operation);
            if let Some(value) = recorded_pre_connect_autocommit(dbc) {
                match replay_autocommit_after_connect(dbc, env, &session, value, login_deadline) {
                    Ok(ReplayOutcome::Success) => {}
                    Ok(ReplayOutcome::Warning(records)) => {
                        return_code = SQL_SUCCESS_WITH_INFO;
                        let mut merged = dbc.diags().records();
                        merged.extend(records);
                        finish_session(dbc.diags(), &session, Ok(SqlOk::WithInfo(merged)));
                    }
                    Ok(ReplayOutcome::FailedSilent(code)) => {
                        terminate_browse_binding(dbc);
                        return SendConnectResult {
                            return_code: code,
                            reply_state: None,
                        };
                    }
                    Err(error) => {
                        let code = finish_session(dbc.diags(), &session, Err(error));
                        terminate_browse_binding(dbc);
                        return SendConnectResult {
                            return_code: code,
                            reply_state: None,
                        };
                    }
                }
            }
            let outcome = if return_code == SQL_SUCCESS_WITH_INFO {
                SqlOk::WithInfo(dbc.diags().records())
            } else {
                SqlOk::Success
            };
            SendConnectResult {
                return_code: finish_dbc(dbc.diags(), env, dbc, Ok(outcome)),
                reply_state: None,
            }
        }
        Ok(response::Body::Operation(operation)) => {
            // A token the sidecar rejected must not be served from the cache
            // to the next connect.
            if operation.sql_state == auth::STATE_AUTHORIZATION
                && let Some(key) = cache_key
            {
                crate::oauth::cache::TokenCache::global().evict(&key);
            }
            let reply_state =
                (!operation.sql_state.is_empty()).then(|| operation.sql_state.clone());
            let return_code = handle_operation(dbc.diags(), &operation);
            SendConnectResult {
                return_code,
                reply_state,
            }
        }
        Ok(_) => {
            dbc.diags()
                .unexpected_reply(SqlState::UnableToConnect, "connect");
            SendConnectResult {
                return_code: SQL_ERROR,
                reply_state: None,
            }
        }
        Err(error) => {
            // An auth rejection during connect is `08001`, not `08S01`.
            SendConnectResult {
                return_code: finish_dbc(
                    dbc.diags(),
                    env,
                    dbc,
                    Err(request_failure(
                        error,
                        SqlState::TimeoutExpired,
                        SqlState::UnableToConnect,
                        "",
                    )),
                ),
                reply_state: None,
            }
        }
    }
}

/// Acquire one OAuth2 access token for the connect.
///
/// The sidecar provider supplies every provider setting; the parsed
/// application string supplies only the host-side OAuth2 keys (secret, tokens,
/// proxy) and `UID`. The config parser needs a string even when the
/// application supplied no parseable keys, so an absent one becomes the empty
/// connection string. A failure yields a typed error for [`finish`]; a success
/// yields the wire material, the token's cache partition, and the refresh
/// context for the session.
fn acquire_oauth2(
    dbc: &Connection,
    parsed: Option<&ConnectionString>,
    provider: &OAuth2Provider,
    allow_interactive: bool,
    cancel: &ConnectCancel,
) -> Result<(AuthMaterial, Option<CacheKey>, auth::RefreshContext), OdbcError> {
    let explicit = parsed.cloned().unwrap_or_else(empty_connection_string);
    let seams = dbc.env().seams().clone();
    auth::oauth2_material(&explicit, provider, allow_interactive, Some(cancel), &seams)
        .map_err(OdbcError::from)
}

/// An empty connection string, used when the sidecar selects OAuth2 and the
/// application supplied no parseable family keys.
fn empty_connection_string() -> ConnectionString {
    ConnectionString::parse("").unwrap_or_default()
}

/// Post the stored default configuration failure on `dbc` when the resolved
/// driver-key location is the default key.
pub(in crate::odbc) fn report_config_failure_for_location(
    dbc: &Connection,
    location: &RegistryLocation,
) -> bool {
    if !location.is_default() {
        return false;
    }
    match dbc.env().config_failure() {
        Some(failure) => {
            dbc.diags().set(failure.sql_state, 0, failure.message);
            true
        }
        None => false,
    }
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

/// Free the DBC (which releases its sidecar session) then the ENV, which
/// reaps the sidecar. The DBC must go first because a live child blocks the ENV
/// free.
#[cfg(windows)]
pub(crate) fn free_test_connection(dbc: &Arc<Connection>, env: &Arc<handles::Environment>) {
    dbc.release();
    let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.handle().get()));
    free_test_environment(env);
}

#[cfg(windows)]
pub(crate) fn free_test_environment(env: &Arc<handles::Environment>) {
    env.dissolve(env_handshake_deadline());
    let _ = handles::free_environment_object(env);
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::Status;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse};
    use flex_odbc_proto::{
        AttributeResponse, AuthConfigResponse, AuthMaterial, AuthMethod, BrowseConnectResponse,
        GetInfoResponse, HelloResponse, OAuth2TokenResponseFields, OperationResponse,
        OperationStatus, Request, Response, auth_material, get_info_response, request, response,
        set_attribute_request,
    };

    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::config::test_support::TestDriverKey;
    use crate::config::{
        REGISTRY_PROTOCOL_TYPE, REGISTRY_SIDECAR_LAUNCH_ARGS, REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
        REGISTRY_SIDECAR_LAUNCH_TIMEOUT, REGISTRY_SQL_DIALECT, REGISTRY_TRANSPORT_ENDPOINT,
        REGISTRY_TRANSPORT_TLS_SERVER_NAME, REGISTRY_TRANSPORT_TOKEN_FILE,
    };
    use crate::error::SidecarError;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::ipc::trust_roots::TrustRootsGuard;
    use crate::oauth::interactive::interactive_allowed;
    use crate::odbc::ffi::{SQLConnect, SQLDisconnect, SQLFreeHandle, SQLSetConnectAttr};
    use crate::odbc::handles;
    use crate::platform::registry;
    use crate::session::lock;
    use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
    use crate::sidecar::{Sidecar, SidecarClient, SidecarConnector};
    use crate::sync::MutexExt;
    use crate::test_certs::TlsIdentity;
    use crate::transport::GrpcClientPlan;
    use std::sync::mpsc::{Receiver, Sender};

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
            let mut request = request.into_inner();
            let request_id = request.request_id;
            let body = {
                let mut state = self.state.lock_recover();
                let caps = state.caps.expect("caps installed");
                match request.body.take() {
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
                            supports_bulk_operations: false,
                            supports_enumeration: false,
                            supports_wide_decimal: false,
                            supports_raw_sql: false,
                            supports_type_info: false,
                            supports_txn_capable: false,
                            supports_get_info_advertisement: false,
                            supports_parameter_arrays: false,
                            supports_transactions: false,
                            supports_user_name: false,
                            supports_browse_connect: false,
                            get_info_values: Vec::new(),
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

    fn install_sidecar(env: &handles::Environment, endpoint: &str) {
        let sidecar = Sidecar::connect_grpc_plaintext(endpoint).expect("sidecar");
        let next_request_id = crate::sidecar::run_handshake(&sidecar, 0, WAIT).expect("handshake");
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
    }

    struct Fixture {
        env_id: EnvId,
        dbc_id: DbcId,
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
            install_sidecar(&env, server.endpoint());
            let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("connection");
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
            let state = self.state.lock_recover();
            match state.auths.last()?.as_ref()?.kind.as_ref()? {
                auth_material::Kind::Integrated(integrated) => Some(integrated.allow_ui),
                _ => None,
            }
        }

        fn connect_count(&self) -> usize {
            self.state.lock_recover().connection_strings.len()
        }

        fn auth_config_count(&self) -> usize {
            self.state.lock_recover().auth_config_requests
        }

        fn diagnostic(&self) -> String {
            self.dbc
                .diags()
                .records()
                .first()
                .map(|record| format!("{}: {}", record.state_str(), record.message))
                .unwrap_or_default()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(self.dbc_id.get())),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(self.env_id.get())),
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

    /// Reject one connect-path request with `Unauthenticated` (or a server
    /// failure) and answer everything else successfully.
    struct Rejecting {
        reject: &'static str,
        server_failure: bool,
    }

    #[async_trait]
    impl SidecarService for Rejecting {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let reject = match request.body.as_ref() {
                Some(request::Body::AllocConnect(_)) => self.reject == "alloc_connect",
                Some(request::Body::AuthConfig(_)) => self.reject == "auth_config",
                Some(request::Body::Connect(_)) => self.reject == "connect",
                _ => false,
            };
            if reject {
                return Err(if self.server_failure {
                    Status::failed_precondition("server failure")
                } else {
                    Status::unauthenticated("auth rejected")
                });
            }
            let body = match request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "reject-test".to_owned(),
                    supports_cancel: false,
                    supports_auth_material: true,
                    supports_auth_config: true,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                    supports_output_parameters: false,
                    supports_integrated_auth: false,
                    supports_certificate_auth: false,
                    supports_bookmarks: false,
                    supports_set_pos: false,
                    supports_bulk_operations: false,
                    supports_enumeration: false,
                    supports_wide_decimal: false,
                    supports_raw_sql: false,
                    supports_type_info: false,
                    supports_txn_capable: false,
                    supports_get_info_advertisement: false,
                    supports_parameter_arrays: false,
                    supports_transactions: false,
                    supports_user_name: false,
                    supports_browse_connect: false,
                    get_info_values: Vec::new(),
                    unimplemented_functions: Vec::new(),
                }),
                Some(request::Body::AuthConfig(_)) => {
                    response::Body::AuthConfig(AuthConfigResponse {
                        success: true,
                        ..Default::default()
                    })
                }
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

    fn rejecting_dbc(
        reject: &'static str,
        server_failure: bool,
    ) -> (
        EnvId,
        DbcId,
        Arc<crate::odbc::handles::Connection>,
        TestServer,
    ) {
        let server = TestServer::start(Rejecting {
            reject,
            server_failure,
        });
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        install_sidecar(&env, server.endpoint());
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(0)).expect("connection");
        let dbc = handles::get_dbc(dbc_id).expect("connection object");
        (env_id, dbc_id, dbc, server)
    }

    #[test]
    fn connect_auth_failure_reports_08001() {
        // alloc_connect_with_deadline
        {
            let server = TestServer::start(Rejecting {
                reject: "alloc_connect",
                server_failure: false,
            });
            let env_id = handles::alloc_env();
            let env = handles::get_env(env_id).expect("environment");
            install_sidecar(&env, server.endpoint());
            let result = alloc_connect_with_deadline(env_id, &env, Some(WAIT));
            let error = match result {
                Err(error) => error,
                Ok(_) => panic!("expected a failed allocation"),
            };
            assert_eq!(finish_alloc_connect_error(&env, error), SQL_ERROR);
            assert_eq!(env.diags().records()[0].state_str(), "08001");
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
                SQL_SUCCESS
            );
        }

        // bind_connection (the connect path)
        {
            let (env_id, dbc_id, dbc, _server) = rejecting_dbc("alloc_connect", false);
            let (return_code, _) = connect(&dbc, "DSN=mock", false);
            assert_eq!(return_code, SQL_ERROR);
            assert_eq!(dbc.diags().records()[0].state_str(), "08001");
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
                SQL_SUCCESS
            );
        }

        // auth_config
        {
            let (env_id, dbc_id, dbc, _server) = rejecting_dbc("auth_config", false);
            let (return_code, _) = connect(&dbc, "DSN=mock", false);
            assert_eq!(return_code, SQL_ERROR);
            assert_eq!(dbc.diags().records()[0].state_str(), "08001");
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
                SQL_SUCCESS
            );
        }

        // send_connect
        {
            let (env_id, dbc_id, dbc, _server) = rejecting_dbc("connect", false);
            let (return_code, _) = connect(&dbc, "DSN=mock", false);
            assert_eq!(return_code, SQL_ERROR);
            assert_eq!(dbc.diags().records()[0].state_str(), "08001");
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
                SQL_SUCCESS
            );
            assert_eq!(
                handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
                SQL_SUCCESS
            );
        }

        // A server failure stays HY000.
        {
            let (env_id, dbc_id, dbc, _server) = rejecting_dbc("alloc_connect", true);
            let (return_code, _) = connect(&dbc, "DSN=mock", false);
            assert_eq!(return_code, SQL_ERROR);
            assert_eq!(dbc.diags().records()[0].state_str(), "HY000");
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
        let state = fixture.state.lock_recover();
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
        let state = fixture.state.lock_recover();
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
        let state = fixture.state.lock_recover();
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

    /// Sets and restores one process-global environment variable.
    struct EnvGuard {
        name: &'static str,
        previous: Option<OsString>,
    }

    impl EnvGuard {
        fn set(name: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(name, value) };
            Self { name, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(self.name, value),
                    None => std::env::remove_var(self.name),
                }
            }
        }
    }

    fn seed_dsn(name: &str, values: &[(&str, &str)]) {
        let map: BTreeMap<String, String> = values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        OdbcIni::from_env()
            .write_dsn(Scope::User, name, "flex-odbc", &map)
            .expect("seed the DSN");
    }

    // --- The `SqlDialect` connection-string/DSN override ---

    #[test]
    fn connection_override_unknown_is_im001_no_request() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "SqlDialect=oracle", false);
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.connect_count(), 0, "no connect request");
        assert_eq!(fixture.auth_config_count(), 0, "no auth_config request");
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");
    }

    #[test]
    fn connection_override_empty_uses_driver_default() {
        for text in ["SqlDialect=", "SqlDialect=   "] {
            let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
            let (return_code, _) = connect(&fixture.dbc, text, false);
            assert_eq!(return_code, SQL_SUCCESS, "{text}: {}", fixture.diagnostic());
            assert_eq!(fixture.connect_count(), 1, "{text}");
            assert_eq!(fixture.dbc.normalizer().name(), "tsql", "{text}");
        }
    }

    #[test]
    fn connection_override_explicit_beats_dsn() {
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-dialect-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        seed_dsn("seam-pg", &[("SqlDialect", "postgres")]);
        seed_dsn("seam-tsql", &[("SqlDialect", "tsql")]);

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-pg;SqlDialect=tsql", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-tsql;SqlDialect=postgres", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "postgres");

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
    }

    #[test]
    fn dsn_override_applies() {
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-dsn-dialect-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        seed_dsn("seam-dsn-pg", &[("SqlDialect", "postgres")]);

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-dsn-pg;", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "postgres");

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
    }

    #[test]
    fn dsn_server_name_updates_the_connection_identity() {
        use crate::odbc::info::{self, InfoValue};

        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-dsn-server-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        seed_dsn("seam-dsn-server", &[("Server", "db.example")]);

        // The DSN's Server value is recorded after resolution.
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-dsn-server;", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.server_name(), "db.example");
        assert_eq!(
            info::get_info(&fixture.dbc, SQL_DATA_SOURCE_NAME).expect("server name"),
            InfoValue::Text("db.example".to_owned())
        );

        // An explicit Server keyword wins over the DSN's Server value.
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(
            &fixture.dbc,
            "DSN=seam-dsn-server;Server=explicit.example;",
            false,
        );
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.server_name(), "explicit.example");
        assert_eq!(
            info::get_info(&fixture.dbc, SQL_DATA_SOURCE_NAME).expect("server name"),
            InfoValue::Text("explicit.example".to_owned())
        );

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
    }

    #[test]
    fn unparseable_connection_string_uses_driver_default() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "SqlDialect={postgres", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");
    }

    #[test]
    fn connection_override_ansi_selects_ansi_profile() {
        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "SqlDialect=ansi", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "ansi");
        assert_eq!(fixture.connect_count(), 1);
    }

    #[test]
    fn dsn_override_ansi_applies() {
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-dsn-ansi-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        seed_dsn("seam-dsn-ansi", &[("SqlDialect", "ansi")]);

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-dsn-ansi;", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "ansi");

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
    }

    #[test]
    fn connection_override_explicit_ansi_beats_dsn() {
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-dialect-ansi-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        seed_dsn("seam-ansi", &[("SqlDialect", "ansi")]);
        seed_dsn("seam-tsql", &[("SqlDialect", "tsql")]);

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-ansi;SqlDialect=tsql", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");

        let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
        let (return_code, _) = connect(&fixture.dbc, "DSN=seam-tsql;SqlDialect=ansi", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert_eq!(fixture.dbc.normalizer().name(), "ansi");

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
    }

    #[test]
    fn unknown_dialect_ansi_like_is_im001_no_request() {
        for raw in ["ansi2", "oracle"] {
            let fixture = Fixture::new(Caps::both(), AuthConfigResponse::default());
            let (return_code, _) = connect(&fixture.dbc, &format!("SqlDialect={raw}"), false);
            assert_eq!(return_code, SQL_ERROR, "{raw}");
            assert!(
                fixture.diagnostic().starts_with("IM001"),
                "{raw}: {}",
                fixture.diagnostic()
            );
            assert_eq!(fixture.connect_count(), 0, "{raw}: no connect request");
            assert_eq!(
                fixture.auth_config_count(),
                0,
                "{raw}: no auth_config request"
            );
            assert_eq!(fixture.dbc.normalizer().name(), "tsql", "{raw}");
        }
    }

    // --- Multi-driver-key connection binding and replay ---

    #[derive(Default)]
    struct KeyFlags {
        fail_alloc_env: AtomicBool,
        fail_alloc_connect: AtomicBool,
        fail_connect: AtomicBool,
        reject_set_attribute: AtomicBool,
        warn_set_attribute: AtomicBool,
        unexpected_set_attribute: AtomicBool,
        fail_set_attribute_transport: AtomicBool,
        hello_failure: AtomicBool,
        supports_transactions: AtomicBool,
        fail_txn_capable: AtomicBool,
        supports_browse_connect: AtomicBool,
        auth_material: AtomicBool,
        auth_config: AtomicBool,
        auth_integrated: AtomicBool,
        auth_certificate: AtomicBool,
    }

    struct KeyState {
        frames: Vec<Frame>,
        next_connection_id: u64,
    }

    #[derive(Clone, PartialEq)]
    enum Frame {
        Hello,
        AllocEnv,
        SetEnvAttr {
            attribute: i32,
            value: i64,
        },
        AllocConnect {
            connection_id: u64,
        },
        Connect {
            connection_id: u64,
            connection_string: String,
        },
        BrowseConnect {
            connection_id: u64,
            in_connection_string: String,
            auth: Option<AuthMaterial>,
        },
        SetAttribute {
            connection_id: u64,
            attribute: i32,
            value: Option<set_attribute_request::Value>,
        },
        GetInfo {
            connection_id: u64,
            info_type: u32,
        },
        Disconnect {
            connection_id: u64,
        },
        FreeConnect {
            connection_id: u64,
        },
        FreeEnv,
    }

    struct KeyProbe {
        flags: Arc<KeyFlags>,
        state: Arc<Mutex<KeyState>>,
    }

    impl KeyProbe {
        fn frames(&self) -> Vec<Frame> {
            self.state.lock_recover().frames.clone()
        }

        fn count(&self, predicate: impl Fn(&Frame) -> bool) -> usize {
            self.frames()
                .iter()
                .filter(|frame| predicate(frame))
                .count()
        }

        fn alloc_connect_ids(&self) -> Vec<u64> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::AllocConnect { connection_id } => Some(connection_id),
                    _ => None,
                })
                .collect()
        }

        fn connect_requests(&self) -> Vec<(u64, String)> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::Connect {
                        connection_id,
                        connection_string,
                    } => Some((connection_id, connection_string)),
                    _ => None,
                })
                .collect()
        }

        fn connect_count(&self) -> usize {
            self.count(|frame| matches!(frame, Frame::Connect { .. }))
        }

        fn browse_requests(&self) -> Vec<(u64, String, Option<AuthMaterial>)> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::BrowseConnect {
                        connection_id,
                        in_connection_string,
                        auth,
                    } => Some((connection_id, in_connection_string, auth)),
                    _ => None,
                })
                .collect()
        }

        fn free_connect_ids(&self) -> Vec<u64> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::FreeConnect { connection_id } => Some(connection_id),
                    _ => None,
                })
                .collect()
        }

        fn disconnect_ids(&self) -> Vec<u64> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::Disconnect { connection_id } => Some(connection_id),
                    _ => None,
                })
                .collect()
        }

        fn set_attributes(&self) -> Vec<(u64, i32, Option<set_attribute_request::Value>)> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::SetAttribute {
                        connection_id,
                        attribute,
                        value,
                    } => Some((connection_id, attribute, value)),
                    _ => None,
                })
                .collect()
        }

        fn get_info_requests(&self) -> Vec<(u64, u32)> {
            self.frames()
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::GetInfo {
                        connection_id,
                        info_type,
                    } => Some((connection_id, info_type)),
                    _ => None,
                })
                .collect()
        }
    }

    fn operation_success(connection_id: u64) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: true,
            connection_id,
            ..Default::default()
        })
    }

    fn operation_error(sql_state: &str, message: &str) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: false,
            status: OperationStatus::Error as i32,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            ..Default::default()
        })
    }

    struct KeyServer {
        flags: Arc<KeyFlags>,
        state: Arc<Mutex<KeyState>>,
    }

    #[allow(clippy::too_many_lines)]
    #[async_trait]
    impl SidecarService for KeyServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let mut request = request.into_inner();
            let request_id = request.request_id;
            if matches!(&request.body, Some(request::Body::SetAttribute(_)))
                && self
                    .flags
                    .fail_set_attribute_transport
                    .load(Ordering::SeqCst)
            {
                return Err(Status::unavailable("set_attribute transport failure"));
            }
            let body = {
                let mut state = self.state.lock_recover();
                match request.body.take() {
                    Some(request::Body::Hello(_)) => {
                        state.frames.push(Frame::Hello);
                        if self.flags.hello_failure.load(Ordering::SeqCst) {
                            return Err(Status::failed_precondition("handshake refused"));
                        }
                        response::Body::Hello(HelloResponse {
                            version: PROTOCOL_VERSION,
                            implementation: "key-test".to_owned(),
                            supports_txn_capable: true,
                            supports_transactions: self
                                .flags
                                .supports_transactions
                                .load(Ordering::SeqCst),
                            supports_browse_connect: self
                                .flags
                                .supports_browse_connect
                                .load(Ordering::SeqCst),
                            supports_auth_material: self.flags.auth_material.load(Ordering::SeqCst),
                            supports_auth_config: self.flags.auth_config.load(Ordering::SeqCst),
                            supports_integrated_auth: self
                                .flags
                                .auth_integrated
                                .load(Ordering::SeqCst),
                            supports_certificate_auth: self
                                .flags
                                .auth_certificate
                                .load(Ordering::SeqCst),
                            ..Default::default()
                        })
                    }
                    Some(request::Body::AllocEnv(_)) => {
                        state.frames.push(Frame::AllocEnv);
                        if self.flags.fail_alloc_env.load(Ordering::SeqCst) {
                            operation_error("08001", "alloc_env refused")
                        } else {
                            operation_success(1)
                        }
                    }
                    Some(request::Body::SetEnvAttr(set)) => {
                        state.frames.push(Frame::SetEnvAttr {
                            attribute: set.attribute,
                            value: set.value,
                        });
                        operation_success(1)
                    }
                    Some(request::Body::AllocConnect(_)) => {
                        if self.flags.fail_alloc_connect.load(Ordering::SeqCst) {
                            state.frames.push(Frame::AllocConnect { connection_id: 0 });
                            operation_error("08001", "alloc_connect refused")
                        } else {
                            let connection_id = state.next_connection_id;
                            state.next_connection_id += 1;
                            state.frames.push(Frame::AllocConnect { connection_id });
                            operation_success(connection_id)
                        }
                    }
                    Some(request::Body::Connect(connect)) => {
                        let connection_id = connect.connection_id;
                        let connection_string = connect.connection_string;
                        state.frames.push(Frame::Connect {
                            connection_id,
                            connection_string,
                        });
                        if self.flags.fail_connect.load(Ordering::SeqCst) {
                            operation_error("08001", "login failed")
                        } else {
                            operation_success(connection_id)
                        }
                    }
                    Some(request::Body::BrowseConnect(browse)) => {
                        let connection_id = browse.connection_id;
                        let in_connection_string = browse.in_connection_string.clone();
                        let auth = browse.auth.clone();
                        state.frames.push(Frame::BrowseConnect {
                            connection_id,
                            in_connection_string,
                            auth,
                        });
                        response::Body::BrowseConnect(BrowseConnectResponse {
                            success: true,
                            complete: true,
                            out_connection_string: browse.in_connection_string,
                            ..Default::default()
                        })
                    }
                    Some(request::Body::SetAttribute(set)) => {
                        let connection_id = set.connection_id;
                        let attribute = set.attribute;
                        state.frames.push(Frame::SetAttribute {
                            connection_id,
                            attribute,
                            value: set.value,
                        });
                        if self.flags.reject_set_attribute.load(Ordering::SeqCst) {
                            response::Body::Attribute(AttributeResponse {
                                success: false,
                                status: OperationStatus::Error as i32,
                                sql_state: "HY024".to_owned(),
                                error_message: "attribute rejected".to_owned(),
                                ..Default::default()
                            })
                        } else if self.flags.warn_set_attribute.load(Ordering::SeqCst) {
                            response::Body::Attribute(AttributeResponse {
                                success: true,
                                status: OperationStatus::SuccessWithInfo as i32,
                                sql_state: "01000".to_owned(),
                                error_message: "attribute warning".to_owned(),
                                ..Default::default()
                            })
                        } else if self.flags.unexpected_set_attribute.load(Ordering::SeqCst) {
                            response::Body::Hello(HelloResponse::default())
                        } else {
                            response::Body::Attribute(AttributeResponse {
                                success: true,
                                ..Default::default()
                            })
                        }
                    }
                    Some(request::Body::GetInfo(get_info)) => {
                        state.frames.push(Frame::GetInfo {
                            connection_id: get_info.connection_id,
                            info_type: get_info.info_type,
                        });
                        if get_info.info_type == u32::from(SQL_TXN_CAPABLE) {
                            if self.flags.fail_txn_capable.load(Ordering::SeqCst) {
                                response::Body::GetInfo(GetInfoResponse {
                                    success: false,
                                    sql_state: "42000".to_owned(),
                                    error_message: "txn capable query failed".to_owned(),
                                    ..Default::default()
                                })
                            } else {
                                let value =
                                    if self.flags.supports_transactions.load(Ordering::SeqCst) {
                                        SQL_TC_DML
                                    } else {
                                        SQL_TC_NONE
                                    };
                                response::Body::GetInfo(GetInfoResponse {
                                    success: true,
                                    value: Some(get_info_response::Value::Number(i64::from(value))),
                                    ..Default::default()
                                })
                            }
                        } else {
                            response::Body::GetInfo(GetInfoResponse {
                                success: false,
                                sql_state: "HYC00".to_owned(),
                                error_message: "information type not supported".to_owned(),
                                ..Default::default()
                            })
                        }
                    }
                    Some(request::Body::Disconnect(disconnect)) => {
                        state.frames.push(Frame::Disconnect {
                            connection_id: disconnect.connection_id,
                        });
                        operation_success(disconnect.connection_id)
                    }
                    Some(request::Body::FreeConnect(free)) => {
                        state.frames.push(Frame::FreeConnect {
                            connection_id: free.connection_id,
                        });
                        operation_success(free.connection_id)
                    }
                    Some(request::Body::FreeEnv(_)) => {
                        state.frames.push(Frame::FreeEnv);
                        operation_success(1)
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

    trait ValueWriter {
        fn write_value(&self, name: &str, value: &str);
    }

    impl ValueWriter for TestDriverKey {
        fn write_value(&self, name: &str, value: &str) {
            self.set(name, value);
        }
    }

    impl ValueWriter for registry::Key {
        fn write_value(&self, name: &str, value: &str) {
            registry::write_string(self, name, value).expect("write registry value");
        }
    }

    fn write_connection_values(key: &impl ValueWriter, endpoint: &str, token: &Path) {
        key.write_value(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.write_value(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
        key.write_value(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        key.write_value(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost");
    }

    #[derive(Clone, Copy)]
    struct ProbeSpec<'a> {
        name: &'a str,
        base_id: u64,
        supports_transactions: bool,
    }

    fn install_probe(
        target: &impl ValueWriter,
        identity: &TlsIdentity,
        token: &Path,
        spec: ProbeSpec<'_>,
        servers: &mut Vec<TestServer>,
        probes: &mut BTreeMap<String, KeyProbe>,
    ) {
        let ProbeSpec {
            name,
            base_id,
            supports_transactions,
        } = spec;
        let flags = Arc::new(KeyFlags::default());
        flags
            .supports_transactions
            .store(supports_transactions, Ordering::SeqCst);
        let state = Arc::new(Mutex::new(KeyState {
            frames: Vec::new(),
            next_connection_id: base_id,
        }));
        let server = TestServer::start_tls(
            KeyServer {
                flags: Arc::clone(&flags),
                state: Arc::clone(&state),
            },
            identity,
            false,
        );
        write_connection_values(target, server.endpoint(), token);
        servers.push(server);
        probes.insert(name.to_owned(), KeyProbe { flags, state });
    }

    struct KeyFixture {
        key: TestDriverKey,
        token: PathBuf,
        identity: TlsIdentity,
        _roots: TrustRootsGuard,
        _temp: tempfile::TempDir,
        servers: Vec<TestServer>,
        probes: BTreeMap<String, KeyProbe>,
        env_id: EnvId,
        dbc_id: DbcId,
        dbc: Arc<Connection>,
        dbc_freed: bool,
    }

    impl KeyFixture {
        fn base_parts() -> (TlsIdentity, TrustRootsGuard, tempfile::TempDir, PathBuf) {
            let identity = TlsIdentity::generate();
            let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                .expect("install the test trust roots");
            let temp = tempfile::tempdir().expect("tempdir");
            let token = temp.path().join("token");
            std::fs::write(&token, b"session-token\n").expect("write token");
            (identity, roots, temp, token)
        }

        fn new() -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::new();
            let mut servers = Vec::new();
            let mut probes = BTreeMap::new();
            install_probe(
                &key,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc",
                    base_id: 100,
                    supports_transactions: false,
                },
                &mut servers,
                &mut probes,
            );
            let alt = key.create_subkey("flex-odbc-alt");
            install_probe(
                &alt,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc-alt",
                    base_id: 200,
                    supports_transactions: false,
                },
                &mut servers,
                &mut probes,
            );
            Self::with_parts(key, token, identity, roots, temp, servers, probes)
        }

        fn new_with_transactions(default_supports: bool, alt_supports: bool) -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::new();
            let mut servers = Vec::new();
            let mut probes = BTreeMap::new();
            install_probe(
                &key,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc",
                    base_id: 100,
                    supports_transactions: default_supports,
                },
                &mut servers,
                &mut probes,
            );
            let alt = key.create_subkey("flex-odbc-alt");
            install_probe(
                &alt,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc-alt",
                    base_id: 200,
                    supports_transactions: alt_supports,
                },
                &mut servers,
                &mut probes,
            );
            Self::with_parts(key, token, identity, roots, temp, servers, probes)
        }

        /// Both keys advertise browse and the selected auth capabilities
        /// before the default environment's sidecar handshake runs.
        fn new_with_browse_auth(
            material: bool,
            config: bool,
            integrated: bool,
            certificate: bool,
        ) -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::new();
            let mut servers = Vec::new();
            let mut probes = BTreeMap::new();
            install_probe(
                &key,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc",
                    base_id: 100,
                    supports_transactions: false,
                },
                &mut servers,
                &mut probes,
            );
            let alt = key.create_subkey("flex-odbc-alt");
            install_probe(
                &alt,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc-alt",
                    base_id: 200,
                    supports_transactions: false,
                },
                &mut servers,
                &mut probes,
            );
            for probe in probes.values() {
                let flags = &probe.flags;
                flags.supports_browse_connect.store(true, Ordering::SeqCst);
                flags.auth_material.store(material, Ordering::SeqCst);
                flags.auth_config.store(config, Ordering::SeqCst);
                flags.auth_integrated.store(integrated, Ordering::SeqCst);
                flags.auth_certificate.store(certificate, Ordering::SeqCst);
            }
            Self::with_parts(key, token, identity, roots, temp, servers, probes)
        }

        fn default_only() -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::new();
            let mut servers = Vec::new();
            let mut probes = BTreeMap::new();
            install_probe(
                &key,
                &identity,
                &token,
                ProbeSpec {
                    name: "flex-odbc",
                    base_id: 100,
                    supports_transactions: false,
                },
                &mut servers,
                &mut probes,
            );
            Self::with_parts(key, token, identity, roots, temp, servers, probes)
        }

        fn without_default() -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::empty();
            Self::with_parts(
                key,
                token,
                identity,
                roots,
                temp,
                Vec::new(),
                BTreeMap::new(),
            )
        }

        fn unusable_default() -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::unusable();
            Self::with_parts(
                key,
                token,
                identity,
                roots,
                temp,
                Vec::new(),
                BTreeMap::new(),
            )
        }

        fn with_parts(
            key: TestDriverKey,
            token: PathBuf,
            identity: TlsIdentity,
            roots: TrustRootsGuard,
            temp: tempfile::TempDir,
            servers: Vec<TestServer>,
            probes: BTreeMap<String, KeyProbe>,
        ) -> Self {
            let env_id = handles::alloc_env();
            let env = handles::get_env(env_id).expect("environment");
            env.establish_sidecar().expect("establish environment");
            let allocated = match alloc_connect(env_id, &env) {
                Ok(allocated) => allocated,
                Err(_) => panic!("allocate connection"),
            };
            let dbc_id = allocated.id;
            let dbc = handles::get_dbc(dbc_id).expect("connection object");
            Self {
                key,
                token,
                identity,
                _roots: roots,
                _temp: temp,
                servers,
                probes,
                env_id,
                dbc_id,
                dbc,
                dbc_freed: false,
            }
        }

        fn add_key(&mut self, name: &str, base_id: u64) -> registry::Key {
            let subkey = self.key.create_subkey(name);
            install_probe(
                &subkey,
                &self.identity,
                &self.token,
                ProbeSpec {
                    name,
                    base_id,
                    supports_transactions: false,
                },
                &mut self.servers,
                &mut self.probes,
            );
            subkey
        }

        fn add_endpoint_key(&mut self, name: &str, endpoint: &str) {
            let subkey = self.key.create_subkey(name);
            write_connection_values(&subkey, endpoint, &self.token);
        }

        fn add_unusable_key(&mut self, name: &str) {
            let subkey = self.key.create_subkey(name);
            registry::write_string(&subkey, REGISTRY_PROTOCOL_TYPE, "protobuf")
                .expect("write protocol type");
            registry::write_string(&subkey, REGISTRY_TRANSPORT_ENDPOINT, "http://127.0.0.1:1")
                .expect("write endpoint");
        }

        fn add_setup_only_key(&mut self, name: &str) {
            let subkey = self.key.create_subkey(name);
            registry::write_string(
                &subkey,
                crate::config::REGISTRY_SETUP_SCHEMA,
                r"C:\setup\schema.json",
            )
            .expect("write setup schema");
            registry::write_string(
                &subkey,
                crate::config::REGISTRY_SETUP_PROVIDER,
                r"C:\setup\provider.exe",
            )
            .expect("write setup provider");
        }

        fn add_launch_key(&mut self, name: &str, executable: &Path, args: &str) {
            let subkey = self.key.create_subkey(name);
            registry::write_string(&subkey, REGISTRY_PROTOCOL_TYPE, "protobuf")
                .expect("write protocol type");
            registry::write_string(
                &subkey,
                REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
                &executable.display().to_string(),
            )
            .expect("write launch executable");
            registry::write_string(&subkey, REGISTRY_SIDECAR_LAUNCH_ARGS, args)
                .expect("write launch args");
            registry::write_string(&subkey, REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "5000")
                .expect("write launch timeout");
        }

        fn set_key_value(&mut self, name: &str, value_name: &str, value: &str) {
            let subkey = self.key.create_subkey(name);
            registry::write_string(&subkey, value_name, value).expect("write driver key value");
        }

        fn env(&self) -> Arc<handles::Environment> {
            handles::get_env(self.env_id).expect("environment")
        }

        fn probe(&self, name: &str) -> &KeyProbe {
            self.probes
                .get(name)
                .unwrap_or_else(|| panic!("probe {name}"))
        }

        fn default_probe(&self) -> &KeyProbe {
            self.probe("flex-odbc")
        }

        fn alt_probe(&self) -> &KeyProbe {
            self.probe("flex-odbc-alt")
        }

        fn handle(&self) -> SQLHANDLE {
            handles::to_handle(self.dbc_id.get())
        }

        fn diagnostic(&self) -> String {
            self.dbc
                .diags()
                .records()
                .first()
                .map(|record| format!("{}: {}", record.state_str(), record.message))
                .unwrap_or_default()
        }

        fn connect(&self, connection_string: &str) -> SQLRETURN {
            connect(&self.dbc, connection_string, false).0
        }

        fn browse(&self, connection_string: &str) -> BrowseConnectOutcome {
            browse_connect(&self.dbc, connection_string)
        }

        fn disconnect(&self) -> SQLRETURN {
            // SAFETY: the handle is live and owned by this fixture.
            unsafe { SQLDisconnect(self.handle()) }
        }

        fn set_attribute(&self, attribute: SQLINTEGER, value: usize) -> SQLRETURN {
            // SAFETY: integer attributes ignore the pointer's pointee; the
            // handle is live and owned by this fixture.
            unsafe { SQLSetConnectAttr(self.handle(), attribute, value as SQLPOINTER, 0) }
        }

        fn sql_connect(&self, server: &str) -> SQLRETURN {
            let mut server = server.as_bytes().to_vec();
            server.push(0);
            let mut empty = [0u8; 1];
            // SAFETY: the buffers are NUL-terminated and the handle is live.
            unsafe {
                SQLConnect(
                    self.handle(),
                    server.as_mut_ptr(),
                    SQL_NTS,
                    empty.as_mut_ptr(),
                    0,
                    empty.as_mut_ptr(),
                    0,
                )
            }
        }

        fn free_dbc(&mut self) -> SQLRETURN {
            // SAFETY: the handle is live and owned by this fixture.
            let rc = unsafe { SQLFreeHandle(SQL_HANDLE_DBC, self.handle()) };
            if rc == SQL_SUCCESS {
                self.dbc_freed = true;
            }
            rc
        }

        fn bound_to_default(&self) -> bool {
            let env = self.env();
            Arc::ptr_eq(&env.session_for_dbc(&self.dbc), &env.default_session())
        }

        fn bound_to_key(&self, identifier: &str) -> bool {
            let env = self.env();
            let location = RegistryLocation::for_connection(Some(identifier));
            let Some(session) = env.session_by_location(location.key()) else {
                return false;
            };
            Arc::ptr_eq(&env.session_for_dbc(&self.dbc), &session)
        }
    }

    impl Drop for KeyFixture {
        fn drop(&mut self) {
            if !self.dbc_freed {
                // SAFETY: the handle is live and owned by this fixture.
                let rc = unsafe { SQLFreeHandle(SQL_HANDLE_DBC, self.handle()) };
                assert_eq!(rc, SQL_SUCCESS, "free the fixture DBC");
            }
            // SAFETY: the handle is live and owned by this fixture.
            let rc =
                unsafe { SQLFreeHandle(SQL_HANDLE_ENV, handles::to_handle(self.env_id.get())) };
            assert_eq!(rc, SQL_SUCCESS, "free the fixture ENV");
        }
    }

    struct IniRoot {
        root: String,
        _guard: EnvGuard,
    }

    impl IniRoot {
        fn new(tag: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let root = format!(
                r"SOFTWARE\FlexOdbcTests\{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
            Self {
                root,
                _guard: guard,
            }
        }

        fn seed(&self, name: &str, driver: &str, values: &[(&str, &str)]) {
            let map: BTreeMap<String, String> = values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect();
            OdbcIni::from_env()
                .write_dsn(Scope::User, name, driver, &map)
                .expect("seed the DSN");
        }

        fn remove(&self, name: &str) {
            OdbcIni::from_env()
                .remove_dsn(Scope::User, name)
                .expect("remove the DSN");
        }

        fn create_bad_dsn(&self, name: &str, driver: &str) {
            let path = format!(r"{}\user\{name}", self.root);
            let key =
                registry::create(registry::Root::CurrentUser, &path).expect("create the DSN key");
            registry::write_string(&key, "Driver", driver).expect("write the Driver value");
            registry::write_u32(&key, "Broken", 1).expect("write a non-string value");
        }
    }

    impl Drop for IniRoot {
        fn drop(&mut self) {
            registry::delete(registry::Root::CurrentUser, &self.root).unwrap_or(());
        }
    }

    #[test]
    fn connect_non_default_key_establishes_a_session_and_binds_the_dbc() {
        let fixture = KeyFixture::new();
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert!(fixture.dbc.is_connected());
        assert_eq!(fixture.env().session_count(), 2);
        let alt = fixture.alt_probe();
        assert_eq!(alt.count(|frame| matches!(frame, Frame::Hello)), 1);
        assert_eq!(alt.count(|frame| matches!(frame, Frame::AllocEnv)), 1);
        assert_eq!(alt.alloc_connect_ids(), vec![200]);
        assert_eq!(alt.connect_count(), 1);
        assert_eq!(alt.connect_requests()[0].0, 200);
    }

    #[test]
    fn connect_reuses_an_existing_non_default_session() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.env().session_count(), 2);
        let alt = fixture.alt_probe();
        assert_eq!(alt.count(|frame| matches!(frame, Frame::Hello)), 1);
        assert_eq!(alt.alloc_connect_ids(), vec![200]);
        assert_eq!(alt.connect_count(), 2);
        assert!(fixture.bound_to_key("flex-odbc-alt"));
    }

    #[test]
    fn connect_failed_non_default_session_establishment_is_not_cached() {
        let fixture = KeyFixture::new();
        fixture
            .alt_probe()
            .flags
            .fail_alloc_env
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08001"),
            "{}",
            fixture.diagnostic()
        );
        let location = RegistryLocation::for_connection(Some("flex-odbc-alt"));
        assert!(
            fixture.env().session_by_location(location.key()).is_none(),
            "a failed establishment is not cached"
        );
        assert_eq!(fixture.env().session_count(), 1);
        assert!(fixture.bound_to_default());
        fixture
            .alt_probe()
            .flags
            .fail_alloc_env
            .store(false, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        let alt = fixture.alt_probe();
        assert_eq!(alt.count(|frame| matches!(frame, Frame::Hello)), 2);
        assert_eq!(alt.count(|frame| matches!(frame, Frame::AllocEnv)), 2);
        assert_eq!(alt.alloc_connect_ids(), vec![200]);
    }

    #[test]
    fn connect_non_default_key_releases_the_default_connection_with_free_connect() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.default_probe().free_connect_ids(), vec![100]);
        assert_eq!(fixture.alt_probe().alloc_connect_ids(), vec![200]);
        assert_eq!(fixture.dbc.connection_id().get(), 200);
    }

    #[test]
    fn connect_non_default_alloc_connect_failure_rolls_back_to_the_previous_binding() {
        let fixture = KeyFixture::new();
        fixture
            .alt_probe()
            .flags
            .fail_alloc_connect
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08001"),
            "{}",
            fixture.diagnostic()
        );
        assert!(
            fixture.bound_to_default(),
            "rollback keeps the previous binding"
        );
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert!(!fixture.dbc.is_connected());
        assert!(fixture.default_probe().free_connect_ids().is_empty());
        assert_eq!(fixture.alt_probe().alloc_connect_ids(), vec![0]);
        fixture
            .alt_probe()
            .flags
            .fail_alloc_connect
            .store(false, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_SUCCESS, "{}", fixture.diagnostic());
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.alt_probe().alloc_connect_ids(), vec![0, 200]);
        assert_eq!(fixture.default_probe().free_connect_ids(), vec![100]);
    }

    #[test]
    fn connect_replays_pre_connect_forwarded_attributes_in_order() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(102, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        let alt = fixture.alt_probe();
        let frames = alt.frames();
        let alloc = frames
            .iter()
            .position(|frame| matches!(frame, Frame::AllocConnect { connection_id: 200 }))
            .expect("alloc_connect on the alt session");
        let connect = frames
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::Connect {
                        connection_id: 200,
                        ..
                    }
                )
            })
            .expect("connect on the alt session");
        assert!(alloc < connect);
        let replayed: Vec<(u64, i32, Option<set_attribute_request::Value>)> = frames
            [alloc + 1..connect]
            .iter()
            .filter_map(|frame| match frame {
                Frame::SetAttribute {
                    connection_id,
                    attribute,
                    value,
                } => Some((*connection_id, *attribute, value.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            replayed,
            vec![(
                200,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(1))
            )]
        );
        // The recorded autocommit is replayed after the connect succeeds, once
        // the sidecar's SQL_TXN_CAPABLE is known.
        let after_connect = &frames[connect + 1..];
        let txn_capable = after_connect
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::GetInfo {
                        connection_id: 200,
                        info_type,
                    } if *info_type == u32::from(SQL_TXN_CAPABLE)
                )
            })
            .expect("SQL_TXN_CAPABLE query after connect");
        let autocommit = after_connect
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::SetAttribute {
                        connection_id: 200,
                        attribute: 102,
                        ..
                    }
                )
            })
            .expect("recorded autocommit replay after connect");
        assert!(txn_capable < autocommit);
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![
                (
                    200,
                    SQL_ATTR_ACCESS_MODE,
                    Some(set_attribute_request::Value::Integer(1))
                ),
                (200, 102, Some(set_attribute_request::Value::Integer(0))),
            ]
        );
    }

    #[test]
    fn connect_replays_duplicate_pre_connect_attribute_once_with_latest_value() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        let alt = fixture.alt_probe();
        let frames = alt.frames();
        let alloc = frames
            .iter()
            .position(|frame| matches!(frame, Frame::AllocConnect { connection_id: 200 }))
            .expect("alloc_connect on the alt session");
        let connect = frames
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::Connect {
                        connection_id: 200,
                        ..
                    }
                )
            })
            .expect("connect on the alt session");
        assert!(alloc < connect);
        let replayed: Vec<(u64, i32, Option<set_attribute_request::Value>)> = frames
            [alloc + 1..connect]
            .iter()
            .filter_map(|frame| match frame {
                Frame::SetAttribute {
                    connection_id,
                    attribute,
                    value,
                } => Some((*connection_id, *attribute, value.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            replayed,
            vec![(
                200,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(0))
            )]
        );
    }

    #[test]
    fn connect_replays_reset_distinct_pre_connect_attributes_once_in_first_set_order() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(102, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![
                (
                    200,
                    SQL_ATTR_ACCESS_MODE,
                    Some(set_attribute_request::Value::Integer(0))
                ),
                (200, 102, Some(set_attribute_request::Value::Integer(0))),
            ]
        );
    }

    #[test]
    fn connect_reconnect_replays_duplicate_pre_connect_attribute_once_again() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![(
                200,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(0))
            )]
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        let default = fixture.default_probe();
        let frames = default.frames();
        let alloc = frames
            .iter()
            .position(|frame| matches!(frame, Frame::AllocConnect { connection_id: 101 }))
            .expect("default alloc_connect");
        let connect = frames
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::Connect {
                        connection_id: 101,
                        ..
                    }
                )
            })
            .expect("default connect");
        assert!(alloc < connect);
        let replayed: Vec<(u64, i32, Option<set_attribute_request::Value>)> = frames
            [alloc + 1..connect]
            .iter()
            .filter_map(|frame| match frame {
                Frame::SetAttribute {
                    connection_id,
                    attribute,
                    value,
                } => Some((*connection_id, *attribute, value.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            replayed,
            vec![(
                101,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(0))
            )]
        );
    }

    #[test]
    fn connect_replay_rejection_fails_with_the_reply_sqlstate_and_leaves_the_dbc_bound_to_the_resolved_session()
     {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .reject_set_attribute
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("HY024"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert!(!fixture.dbc.is_connected());
        assert_eq!(fixture.alt_probe().connect_count(), 0);
        assert_eq!(fixture.default_probe().free_connect_ids(), vec![100]);
    }

    #[test]
    fn connect_failure_after_binding_leaves_the_dbc_bound_to_the_resolved_session() {
        let fixture = KeyFixture::new();
        fixture
            .alt_probe()
            .flags
            .fail_connect
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08001"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert!(!fixture.dbc.is_connected());
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().free_connect_ids(), vec![100]);
    }

    #[test]
    fn connect_reconnect_to_the_default_key_rebinds_and_replays() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 101);
        assert!(fixture.dbc.is_connected());
        let default = fixture.default_probe();
        assert_eq!(default.alloc_connect_ids(), vec![100, 101]);
        assert_eq!(default.free_connect_ids(), vec![100]);
        let attrs = default.set_attributes();
        assert!(
            attrs.contains(&(
                101,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(1))
            )),
            "replayed on the default session: {attrs:?}"
        );
        let frames = default.frames();
        let alloc = frames
            .iter()
            .position(|frame| matches!(frame, Frame::AllocConnect { connection_id: 101 }))
            .expect("default alloc_connect");
        let connect = frames
            .iter()
            .position(|frame| {
                matches!(
                    frame,
                    Frame::Connect {
                        connection_id: 101,
                        ..
                    }
                )
            })
            .expect("default connect");
        assert!(alloc < connect);
        assert!(frames[alloc + 1..connect].iter().any(|frame| matches!(
            frame,
            Frame::SetAttribute {
                connection_id: 101,
                attribute: SQL_ATTR_ACCESS_MODE,
                ..
            }
        )));
        assert_eq!(fixture.alt_probe().free_connect_ids(), vec![200]);
    }

    #[test]
    fn connect_disconnect_retains_the_binding_and_reconnect_to_the_same_key_reuses_it() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert!(!fixture.dbc.is_connected());
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert_eq!(fixture.alt_probe().disconnect_ids(), vec![200]);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert_eq!(fixture.alt_probe().alloc_connect_ids(), vec![200]);
        assert_eq!(fixture.alt_probe().connect_count(), 2);
    }

    #[test]
    fn connect_reconnect_to_another_key_rebinds() {
        let mut fixture = KeyFixture::new();
        fixture.add_key("flex-odbc-alt2", 300);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt2;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt2"));
        assert_eq!(fixture.dbc.connection_id().get(), 300);
        assert_eq!(
            fixture.probe("flex-odbc-alt2").alloc_connect_ids(),
            vec![300]
        );
        assert_eq!(fixture.probe("flex-odbc-alt2").connect_count(), 1);
        assert_eq!(fixture.alt_probe().free_connect_ids(), vec![200]);
        assert_eq!(fixture.default_probe().free_connect_ids(), vec![100]);
    }

    #[test]
    fn connect_default_key_uses_the_default_session_without_a_new_frame() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.env().session_count(), 1);
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        let default = fixture.default_probe();
        assert_eq!(default.count(|frame| matches!(frame, Frame::Hello)), 1);
        assert_eq!(default.count(|frame| matches!(frame, Frame::AllocEnv)), 1);
        assert_eq!(
            default.count(|frame| matches!(frame, Frame::SetEnvAttr { .. })),
            0
        );
        assert_eq!(default.alloc_connect_ids(), vec![100]);
        assert_eq!(default.connect_count(), 1);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_records_only_pre_connect_forwarded_sets_and_clears_on_dbc_free() {
        let mut fixture = KeyFixture::new_with_transactions(true, false);
        fixture
            .default_probe()
            .flags
            .reject_set_attribute
            .store(true, Ordering::SeqCst);
        assert_eq!(
            fixture.set_attribute(103, 1),
            SQL_ERROR,
            "a rejected pre-connect set fails"
        );
        assert!(fixture.dbc.pre_connect_attributes().is_empty());
        fixture
            .default_probe()
            .flags
            .reject_set_attribute
            .store(false, Ordering::SeqCst);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(102, 0),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.pre_connect_attributes().len(), 2);
        assert_eq!(fixture.free_dbc(), SQL_SUCCESS);
        assert!(
            fixture.dbc.pre_connect_attributes().is_empty(),
            "SQLFreeHandle(DBC) clears the pre-connect record"
        );
    }

    #[test]
    fn connect_post_connect_sets_are_not_recorded() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.dbc.pre_connect_attributes().is_empty());
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![(
                200,
                SQL_ATTR_ACCESS_MODE,
                Some(set_attribute_request::Value::Integer(1))
            )]
        );
    }

    #[test]
    fn connect_pre_connect_forwarded_set_on_host_only_default_session_fails_and_is_not_replayed() {
        let mut fixture = KeyFixture::without_default();
        fixture.add_key("flex-odbc-alt", 200);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_ACCESS_MODE, 1),
            SQL_ERROR,
            "host-only default session cannot forward"
        );
        assert!(
            fixture.diagnostic().starts_with("08S01"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.dbc.pre_connect_attributes().is_empty());
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert!(fixture.alt_probe().set_attributes().is_empty());
    }

    #[test]
    fn connect_already_open_08002_applies_to_every_connect() {
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        for string in ["DRIVER=flex-odbc-alt;", "DRIVER=flex-odbc;", ""] {
            let rc = fixture.connect(string);
            assert_eq!(rc, SQL_ERROR, "{string:?}");
            assert!(
                fixture.diagnostic().starts_with("08002"),
                "{string:?}: {}",
                fixture.diagnostic()
            );
        }
        let rc = fixture.sql_connect("whatever");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08002"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_sql_dialect_override_wins_over_the_driver_key_default() {
        let ini = IniRoot::new("connect-dialect-multi");
        ini.seed("alt-dialect", "flex-odbc-alt", &[("SqlDialect", "tsql")]);
        let mut fixture = KeyFixture::new();
        fixture.set_key_value("flex-odbc-alt", REGISTRY_SQL_DIALECT, "ansi");

        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.normalizer().name(), "ansi");
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);

        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;SqlDialect=tsql"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);

        assert_eq!(
            fixture.connect("DSN=alt-dialect;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);

        assert_eq!(
            fixture.connect("DRIVER=flex-odbc;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.normalizer().name(), "tsql");
    }

    #[test]
    fn connect_resolves_the_driver_key_from_explicit_driver() {
        let fixture = KeyFixture::new();
        assert!(
            !resolve_connection_location("DRIVER=flex-odbc-alt;").is_default(),
            "explicit DRIVER selects the second key"
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_resolves_the_driver_key_from_the_dsn_driver_value() {
        let ini = IniRoot::new("connect-dsn-driver");
        ini.seed("alt-dsn", "flex-odbc-alt", &[]);
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DSN=alt-dsn;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_blank_driver_suppresses_dsn_lookup_and_uses_flex_odbc() {
        let ini = IniRoot::new("connect-blank-driver");
        ini.seed("alt-dsn", "flex-odbc-alt", &[]);
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DSN=alt-dsn;DRIVER=;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.default_probe().connect_count(), 1);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_explicit_driver_wins_over_the_dsn_driver_value() {
        let ini = IniRoot::new("connect-explicit-wins");
        ini.seed("alt-dsn", "flex-odbc-alt", &[]);
        ini.seed("default-dsn", "flex-odbc", &[]);
        {
            let fixture = KeyFixture::new();
            assert_eq!(
                fixture.connect("DSN=alt-dsn;DRIVER=flex-odbc;"),
                SQL_SUCCESS,
                "{}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_default());
            assert_eq!(fixture.default_probe().connect_count(), 1);
            assert_eq!(fixture.alt_probe().frames().len(), 0);
        }
        {
            let fixture = KeyFixture::new();
            assert_eq!(
                fixture.connect("DSN=default-dsn;DRIVER=flex-odbc-alt;"),
                SQL_SUCCESS,
                "{}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_key("flex-odbc-alt"));
            assert_eq!(fixture.alt_probe().connect_count(), 1);
            assert_eq!(fixture.default_probe().connect_count(), 0);
        }
    }

    #[test]
    fn connect_explicit_driver_suppresses_dsn_lookup_regardless_of_keyword_order() {
        let ini = IniRoot::new("connect-suppress-order");
        ini.seed("alt-dsn", "flex-odbc-alt", &[]);
        let fixture = KeyFixture::new();
        for string in [
            "DSN=alt-dsn;DRIVER=flex-odbc;",
            "DRIVER=flex-odbc;DSN=alt-dsn;",
        ] {
            assert_eq!(
                fixture.connect(string),
                SQL_SUCCESS,
                "{string}: {}",
                fixture.diagnostic()
            );
            assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        }
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.default_probe().connect_count(), 2);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_repeated_keywords_use_the_first_occurrence() {
        let ini = IniRoot::new("connect-repeated-keywords");
        ini.seed("alt-dsn", "flex-odbc-alt", &[]);
        ini.seed("default-dsn", "flex-odbc", &[]);
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DSN=alt-dsn;DSN=default-dsn;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc;DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().connect_count(), 1);
    }

    #[test]
    fn connect_unparseable_string_or_missing_dsn_uses_flex_odbc() {
        let fixture = KeyFixture::new();
        for string in ["DSN={unterminated", "DSN", "DSN=missing-dsn;"] {
            assert_eq!(
                fixture.connect(string),
                SQL_SUCCESS,
                "{string}: {}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_default(), "{string}");
            assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        }
        assert_eq!(fixture.default_probe().connect_count(), 3);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_dsn_registry_read_error_yields_no_identifier() {
        let ini = IniRoot::new("connect-bad-dsn");
        ini.create_bad_dsn("BadDsn", "flex-odbc-alt");
        assert!(resolve_connection_location("DSN=BadDsn;").is_default());
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.connect("DSN=BadDsn;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.default_probe().connect_count(), 1);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_filedns_only_string_yields_no_identifier() {
        let fixture = KeyFixture::new();
        assert!(resolve_connection_location("FILEDSN=whatever.dsn;").is_default());
        assert_eq!(
            fixture.connect("FILEDSN=whatever.dsn;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.default_probe().connect_count(), 1);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_server_name_default_is_an_ordinary_dsn_name() {
        let ini = IniRoot::new("connect-server-default");
        ini.seed("Default", "flex-odbc-alt", &[]);
        let fixture = KeyFixture::new();
        assert_eq!(
            fixture.sql_connect("DEFAULT"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        ini.remove("Default");
        assert_eq!(
            fixture.sql_connect("DEFAULT"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.alt_probe().connect_count(), 1);
        assert_eq!(fixture.default_probe().connect_count(), 1);
    }

    #[test]
    fn connect_unregistered_second_identifier_falls_back_to_flex_odbc() {
        let ini = IniRoot::new("connect-unregistered");
        ini.seed("unreg-dsn", "unregistered-alt", &[]);
        let fixture = KeyFixture::new();
        for string in [
            "DRIVER=unregistered-alt;",
            r"DRIVER=C:\drivers\unregistered.dll;",
            "DSN=unreg-dsn;",
        ] {
            assert!(resolve_connection_location(string).is_default(), "{string}");
            assert_eq!(
                fixture.connect(string),
                SQL_SUCCESS,
                "{string}: {}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_default(), "{string}");
            assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        }
        assert_eq!(fixture.default_probe().connect_count(), 3);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_setup_only_second_key_reports_im002() {
        let mut fixture = KeyFixture::default_only();
        fixture.add_setup_only_key("flex-odbc-alt");
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM002"),
            "{}",
            fixture.diagnostic()
        );
        let location = RegistryLocation::for_connection(Some("flex-odbc-alt"));
        assert!(fixture.env().session_by_location(location.key()).is_none());
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_unusable_second_key_reports_im001() {
        let mut fixture = KeyFixture::default_only();
        fixture.add_unusable_key("flex-odbc-alt");
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM001"),
            "{}",
            fixture.diagnostic()
        );
        let location = RegistryLocation::for_connection(Some("flex-odbc-alt"));
        assert!(fixture.env().session_by_location(location.key()).is_none());
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_missing_default_key_does_not_block_a_registered_second_key() {
        let mut fixture = KeyFixture::without_default();
        fixture.add_key("flex-odbc-alt", 200);
        assert_eq!(
            fixture
                .env()
                .config_failure()
                .map(|failure| failure.sql_state),
            Some("IM002")
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_key("flex-odbc-alt"));
        assert_eq!(fixture.dbc.connection_id().get(), 200);
        assert_eq!(fixture.alt_probe().connect_count(), 1);
    }

    #[test]
    fn connect_missing_default_key_reports_im002_for_the_default_key() {
        let mut fixture = KeyFixture::without_default();
        fixture.add_key("flex-odbc-alt", 200);
        let rc = fixture.connect("DRIVER=flex-odbc;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("IM002"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 0);
        assert_eq!(fixture.alt_probe().frames().len(), 0);
    }

    #[test]
    fn connect_config_failed_default_env_with_empty_input_reports_the_stored_failure() {
        {
            let fixture = KeyFixture::without_default();
            assert_eq!(fixture.connect(""), SQL_ERROR);
            assert!(
                fixture.diagnostic().starts_with("IM002"),
                "{}",
                fixture.diagnostic()
            );
            assert_eq!(fixture.sql_connect(""), SQL_ERROR);
            assert!(
                fixture.diagnostic().starts_with("IM002"),
                "{}",
                fixture.diagnostic()
            );
        }
        {
            let fixture = KeyFixture::unusable_default();
            assert_eq!(fixture.connect(""), SQL_ERROR);
            assert!(
                fixture.diagnostic().starts_with("IM001"),
                "{}",
                fixture.diagnostic()
            );
            assert_eq!(fixture.sql_connect(""), SQL_ERROR);
            assert!(
                fixture.diagnostic().starts_with("IM001"),
                "{}",
                fixture.diagnostic()
            );
        }
    }

    #[test]
    fn connect_config_failed_default_env_with_a_valid_second_key_connects() {
        {
            let mut fixture = KeyFixture::without_default();
            fixture.add_key("flex-odbc-alt", 200);
            assert_eq!(
                fixture.connect("DRIVER=flex-odbc-alt;"),
                SQL_SUCCESS,
                "{}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_key("flex-odbc-alt"));
            assert_eq!(fixture.dbc.connection_id().get(), 200);
        }
        {
            let mut fixture = KeyFixture::unusable_default();
            fixture.add_key("flex-odbc-alt", 200);
            assert_eq!(
                fixture.connect("DRIVER=flex-odbc-alt;"),
                SQL_SUCCESS,
                "{}",
                fixture.diagnostic()
            );
            assert!(fixture.bound_to_key("flex-odbc-alt"));
            assert_eq!(fixture.dbc.connection_id().get(), 200);
        }
    }

    #[test]
    fn connect_non_default_transport_failure_reports_08001_on_the_dbc() {
        let mut fixture = KeyFixture::default_only();
        fixture.add_endpoint_key("flex-odbc-alt", "https://127.0.0.1:1");
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08001"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_non_default_handshake_failure_reports_hy000_on_the_dbc() {
        let fixture = KeyFixture::new();
        fixture
            .alt_probe()
            .flags
            .hello_failure
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("HY000"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_non_default_launch_failure_reports_08001_on_the_dbc() {
        let mut fixture = KeyFixture::default_only();
        let temp = tempfile::tempdir().expect("tempdir");
        let cmd = std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        let failing =
            crate::platform::security::long_temp_path(temp.path()).join("failing-sidecar.exe");
        std::fs::copy(&cmd, &failing).expect("copy the shell");
        fixture.add_launch_key("flex-odbc-alt", &failing, "/c exit 1");
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08001"),
            "{}",
            fixture.diagnostic()
        );
        assert!(fixture.bound_to_default());
        assert_eq!(fixture.dbc.connection_id().get(), 100);
        assert_eq!(fixture.default_probe().connect_count(), 0);
    }

    #[test]
    fn connect_replay_drops_recorded_autocommit_off_when_txn_capable_is_none() {
        let fixture = KeyFixture::new_with_transactions(true, false);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::On,
            "a pre-connect set does not move the mirror"
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.alt_probe().get_info_requests(), vec![(200, 46)]);
        assert!(
            fixture.alt_probe().set_attributes().is_empty(),
            "SQL_TC_NONE drops the recorded autocommit without a 102 frame"
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::On);
        assert!(fixture.dbc.is_connected());
        assert!(fixture.dbc.diags().is_empty());
    }

    #[test]
    fn connect_replay_txn_capable_query_failure_fails_connect_and_tears_down() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .fail_txn_capable
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("42000"),
            "{}",
            fixture.diagnostic()
        );
        assert!(!fixture.dbc.is_connected());
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::On,
            "a failed query keeps the mirror On"
        );
        assert!(fixture.alt_probe().set_attributes().is_empty());
        assert_eq!(fixture.alt_probe().free_connect_ids(), vec![200]);
    }

    #[test]
    fn connect_replay_updates_the_autocommit_mirror_and_disconnect_resets_it() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::On,
            "a pre-connect set does not move the mirror"
        );
        assert_eq!(
            fixture.connect("DRIVER=flex-odbc-alt;"),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::Off);
        assert_eq!(
            fixture.alt_probe().get_info_requests(),
            vec![(200, SQL_TXN_CAPABLE as u32)]
        );
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![(
                200,
                SQL_ATTR_AUTOCOMMIT,
                Some(set_attribute_request::Value::Integer(0))
            )]
        );
        assert_eq!(fixture.disconnect(), SQL_SUCCESS);
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::On,
            "a successful disconnect resets the mirror to On"
        );
    }

    #[test]
    fn connect_replay_transport_failure_leaves_the_mirror_unknown() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .fail_set_attribute_transport
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("08S01"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::Unknown,
            "an outcome-unknown replay leaves the mirror Unknown"
        );
        assert!(!fixture.dbc.is_connected());
    }

    #[test]
    fn connect_replay_unexpected_reply_leaves_the_mirror_unknown() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .unexpected_set_attribute
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("HY000"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::Unknown,
            "an unexpected replay reply leaves the mirror Unknown"
        );
        assert!(!fixture.dbc.is_connected());
    }

    #[test]
    fn connect_replay_rejection_fails_connect_and_tears_down() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .reject_set_attribute
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_ERROR);
        assert!(
            fixture.diagnostic().starts_with("HY024"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.dbc.attributes().autocommit(),
            AutocommitMirror::On,
            "a rejected replay keeps the mirror On"
        );
        assert!(!fixture.dbc.is_connected());
        assert_eq!(fixture.alt_probe().free_connect_ids(), vec![200]);
    }

    #[test]
    fn connect_replay_success_with_info_propagates_connect_warning() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .warn_set_attribute
            .store(true, Ordering::SeqCst);
        let rc = fixture.connect("DRIVER=flex-odbc-alt;");
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO, "{}", fixture.diagnostic());
        assert!(
            fixture.diagnostic().starts_with("01000"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::Off);
        assert!(fixture.dbc.is_connected());
    }

    #[test]
    fn browse_connect_replays_pre_connect_autocommit_after_completion() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        fixture
            .alt_probe()
            .flags
            .supports_browse_connect
            .store(true, Ordering::SeqCst);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        let outcome = fixture.browse("DRIVER=flex-odbc-alt;");
        assert!(
            matches!(
                outcome,
                BrowseConnectOutcome::Complete {
                    return_code: SQL_SUCCESS,
                    ..
                }
            ),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.alt_probe().get_info_requests(),
            vec![(200, SQL_TXN_CAPABLE as u32)]
        );
        assert_eq!(
            fixture.alt_probe().set_attributes(),
            vec![(
                200,
                SQL_ATTR_AUTOCOMMIT,
                Some(set_attribute_request::Value::Integer(0))
            )]
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::Off);
        assert!(fixture.dbc.is_connected());
    }

    #[test]
    fn browse_connect_drops_pre_connect_autocommit_when_txn_capable_is_none() {
        let fixture = KeyFixture::new_with_transactions(false, false);
        fixture
            .alt_probe()
            .flags
            .supports_browse_connect
            .store(true, Ordering::SeqCst);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        let outcome = fixture.browse("DRIVER=flex-odbc-alt;");
        assert!(
            matches!(
                outcome,
                BrowseConnectOutcome::Complete {
                    return_code: SQL_SUCCESS,
                    ..
                }
            ),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(
            fixture.alt_probe().get_info_requests(),
            vec![(200, SQL_TXN_CAPABLE as u32)]
        );
        assert!(
            fixture.alt_probe().set_attributes().is_empty(),
            "SQL_TC_NONE drops the recorded autocommit without a 102 frame"
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::On);
        assert!(fixture.dbc.is_connected());
    }

    #[test]
    fn browse_connect_replay_rejection_fails_completion_and_tears_down() {
        let fixture = KeyFixture::new_with_transactions(true, true);
        fixture
            .alt_probe()
            .flags
            .supports_browse_connect
            .store(true, Ordering::SeqCst);
        assert_eq!(
            fixture.set_attribute(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS,
            "{}",
            fixture.diagnostic()
        );
        fixture
            .alt_probe()
            .flags
            .reject_set_attribute
            .store(true, Ordering::SeqCst);
        let outcome = fixture.browse("DRIVER=flex-odbc-alt;");
        assert!(
            matches!(outcome, BrowseConnectOutcome::Failed),
            "{}",
            fixture.diagnostic()
        );
        assert!(
            fixture.diagnostic().starts_with("HY024"),
            "{}",
            fixture.diagnostic()
        );
        assert_eq!(fixture.dbc.attributes().autocommit(), AutocommitMirror::On);
        assert!(!fixture.dbc.is_connected());
        assert!(!fixture.dbc.browse_active());
        assert_eq!(fixture.dbc.connection_id().get(), 0);
        assert_eq!(fixture.alt_probe().free_connect_ids(), vec![200]);
    }

    fn browse_fixture_with_auth(
        material: bool,
        config: bool,
        integrated: bool,
        certificate: bool,
    ) -> KeyFixture {
        KeyFixture::new_with_browse_auth(material, config, integrated, certificate)
    }

    #[test]
    fn browse_connect_sends_redacted_wire_string_and_structured_auth() {
        let fixture = browse_fixture_with_auth(true, true, true, true);
        let outcome =
            fixture.browse("DRIVER=flex-odbc-alt;DSN=mock;UID=alice;PWD=secret;Database=app;");
        assert!(
            matches!(
                outcome,
                BrowseConnectOutcome::Complete {
                    return_code: SQL_SUCCESS,
                    ..
                }
            ),
            "{}",
            fixture.diagnostic()
        );
        let requests = fixture.alt_probe().browse_requests();
        assert_eq!(requests.len(), 1);
        let (_, wire, auth) = &requests[0];
        assert_eq!(
            wire, "DRIVER=flex-odbc-alt;DSN=mock;UID=alice;Database=app;",
            "the wire string drops PWD"
        );
        assert!(!wire.contains("secret"), "{wire}");
        match auth.as_ref().and_then(|material| material.kind.as_ref()) {
            Some(auth_material::Kind::Basic(basic)) => {
                assert_eq!(basic.user, "alice");
                assert_eq!(basic.password, "secret");
            }
            other => panic!("expected Basic material, got {other:?}"),
        }
    }

    #[test]
    fn browse_connect_unparseable_input_sends_no_material() {
        let fixture = browse_fixture_with_auth(true, true, true, true);
        let outcome = fixture
            .browse("DRIVER=flex-odbc-alt;DSN=mock;bare segment;UID=user;PWD=secret;ApiKey=k;");
        assert!(
            matches!(outcome, BrowseConnectOutcome::Complete { .. }),
            "{}",
            fixture.diagnostic()
        );
        let requests = fixture.default_probe().browse_requests();
        assert_eq!(requests.len(), 1);
        let (_, wire, auth) = &requests[0];
        assert_eq!(auth, &None, "a strict-parse failure sends no material");
        for kept in ["DSN=mock", "bare segment", "UID=user"] {
            assert!(wire.contains(kept), "{wire}");
        }
        for dropped in ["PWD", "ApiKey", "secret"] {
            assert!(!wire.contains(dropped), "{wire}");
        }
    }

    #[test]
    fn browse_connect_material_family_without_material_bit_is_im001() {
        for (input, family) in [
            (
                "DRIVER=flex-odbc-alt;DSN=mock;UID=alice;PWD=secret;",
                "basic",
            ),
            ("DRIVER=flex-odbc-alt;DSN=mock;ApiKey=secret;", "api_key"),
            (
                "DRIVER=flex-odbc-alt;DSN=mock;AccessToken=secret;",
                "bearer",
            ),
        ] {
            let fixture = browse_fixture_with_auth(false, false, false, false);
            let outcome = fixture.browse(input);
            assert!(
                matches!(outcome, BrowseConnectOutcome::Failed),
                "{input}: {}",
                fixture.diagnostic()
            );
            let diagnostic = fixture.diagnostic();
            assert!(diagnostic.starts_with("IM001"), "{input}: {diagnostic}");
            assert!(
                diagnostic.contains(&format!(
                    "The sidecar does not support {family} authentication"
                )),
                "{input}: {diagnostic}"
            );
            assert!(!diagnostic.contains("secret"), "{input}: {diagnostic}");
            let probe = fixture.alt_probe();
            assert!(probe.alloc_connect_ids().is_empty(), "{input}");
            assert!(probe.browse_requests().is_empty(), "{input}");
        }
    }

    #[test]
    fn browse_connect_uid_only_and_anonymous_need_no_material_bit() {
        for (input, keeps_uid) in [
            ("DRIVER=flex-odbc-alt;DSN=mock;UID=alice;", true),
            ("DRIVER=flex-odbc-alt;DSN=mock;", false),
        ] {
            let fixture = browse_fixture_with_auth(false, false, false, false);
            let outcome = fixture.browse(input);
            assert!(
                matches!(outcome, BrowseConnectOutcome::Complete { .. }),
                "{input}: {}",
                fixture.diagnostic()
            );
            let requests = fixture.alt_probe().browse_requests();
            assert_eq!(requests.len(), 1, "{input}");
            let (_, wire, auth) = &requests[0];
            assert_eq!(auth, &None, "{input}");
            assert_eq!(wire.contains("UID=alice;"), keeps_uid, "{input}: {wire}");
        }
    }

    #[test]
    fn browse_connect_integrated_certificate_and_oauth2_bits_are_required() {
        for (input, family, config, integrated, certificate) in [
            (
                "DRIVER=flex-odbc-alt;DSN=mock;Trusted_Connection=yes;",
                "integrated",
                true,
                false,
                true,
            ),
            (
                r"DRIVER=flex-odbc-alt;DSN=mock;CertificateFile=C:\temp\client.pfx;",
                "certificate",
                true,
                true,
                false,
            ),
            (
                "DRIVER=flex-odbc-alt;DSN=mock;OAuth2AccessToken=token;",
                "oauth2",
                false,
                true,
                true,
            ),
        ] {
            let fixture = browse_fixture_with_auth(true, config, integrated, certificate);
            let outcome = fixture.browse(input);
            assert!(
                matches!(outcome, BrowseConnectOutcome::Failed),
                "{input}: {}",
                fixture.diagnostic()
            );
            let diagnostic = fixture.diagnostic();
            assert!(diagnostic.starts_with("IM001"), "{input}: {diagnostic}");
            assert!(
                diagnostic.contains(&format!(
                    "The sidecar does not support {family} authentication"
                )),
                "{input}: {diagnostic}"
            );
            let probe = fixture.alt_probe();
            assert!(probe.alloc_connect_ids().is_empty(), "{input}");
            assert!(probe.browse_requests().is_empty(), "{input}");
        }
    }

    #[test]
    fn browse_connect_sends_all_material_families_when_bits_are_advertised() {
        // Integrated: allow_ui is the browse completion mode (true).
        {
            let fixture = browse_fixture_with_auth(true, true, true, true);
            let outcome = fixture.browse("DRIVER=flex-odbc-alt;DSN=mock;Trusted_Connection=yes;");
            assert!(
                matches!(outcome, BrowseConnectOutcome::Complete { .. }),
                "{}",
                fixture.diagnostic()
            );
            let requests = fixture.alt_probe().browse_requests();
            match requests[0]
                .2
                .as_ref()
                .and_then(|material| material.kind.as_ref())
            {
                Some(auth_material::Kind::Integrated(integrated)) => {
                    assert!(integrated.allow_ui, "browse uses allow_ui = true");
                }
                other => panic!("expected Integrated material, got {other:?}"),
            }
        }
        // Certificate.
        {
            let fixture = browse_fixture_with_auth(true, true, true, true);
            let outcome = fixture
                .browse(r"DRIVER=flex-odbc-alt;DSN=mock;CertificateFile=C:\temp\client.pfx;");
            assert!(
                matches!(outcome, BrowseConnectOutcome::Complete { .. }),
                "{}",
                fixture.diagnostic()
            );
            let requests = fixture.alt_probe().browse_requests();
            match requests[0]
                .2
                .as_ref()
                .and_then(|material| material.kind.as_ref())
            {
                Some(auth_material::Kind::Certificate(_)) => {}
                other => panic!("expected Certificate material, got {other:?}"),
            }
        }
        // OAuth2 from a literal token.
        {
            let fixture = browse_fixture_with_auth(true, true, true, true);
            let outcome = fixture.browse("DRIVER=flex-odbc-alt;DSN=mock;OAuth2AccessToken=token;");
            assert!(
                matches!(outcome, BrowseConnectOutcome::Complete { .. }),
                "{}",
                fixture.diagnostic()
            );
            let requests = fixture.alt_probe().browse_requests();
            match requests[0]
                .2
                .as_ref()
                .and_then(|material| material.kind.as_ref())
            {
                Some(auth_material::Kind::Oauth2(oauth2)) => {
                    assert_eq!(oauth2.access_token, "token");
                    assert_eq!(oauth2.token_type, "Bearer");
                }
                other => panic!("expected OAuth2 material, got {other:?}"),
            }
        }
        // Anonymous and UidOnly send material when the bit is advertised.
        {
            let fixture = browse_fixture_with_auth(true, true, true, true);
            let outcome = fixture.browse("DRIVER=flex-odbc-alt;DSN=mock;UID=alice;");
            assert!(
                matches!(outcome, BrowseConnectOutcome::Complete { .. }),
                "{}",
                fixture.diagnostic()
            );
            let requests = fixture.alt_probe().browse_requests();
            match requests[0]
                .2
                .as_ref()
                .and_then(|material| material.kind.as_ref())
            {
                Some(auth_material::Kind::UidOnly(uid_only)) => {
                    assert_eq!(uid_only.user, "alice");
                }
                other => panic!("expected UidOnly material, got {other:?}"),
            }
        }
    }

    #[test]
    fn browse_connect_provider_only_oauth2_is_im001() {
        let fixture = browse_fixture_with_auth(true, true, true, true);
        let outcome = fixture.browse("DRIVER=flex-odbc-alt;DSN=mock;OAuth2ClientSecret=secret;");
        assert!(
            matches!(outcome, BrowseConnectOutcome::Failed),
            "{}",
            fixture.diagnostic()
        );
        let diagnostic = fixture.diagnostic();
        assert!(diagnostic.starts_with("IM001"), "{diagnostic}");
        assert!(
            diagnostic.contains("the OAuth2 family requires OAuth2AccessToken"),
            "{diagnostic}"
        );
        assert!(!diagnostic.contains("secret"), "{diagnostic}");
        let probe = fixture.alt_probe();
        assert!(probe.alloc_connect_ids().is_empty());
        assert!(probe.browse_requests().is_empty());
    }

    // --- Cancellation during an idle-closed reopen (T2) ---

    fn reopen_plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: Some(Duration::from_millis(25)),
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        }
    }

    struct BlockingReopenConnector {
        first: Mutex<Option<Arc<Sidecar>>>,
        second: Mutex<Option<Arc<Sidecar>>>,
        started: Mutex<Option<Sender<()>>>,
        release: Mutex<Option<Receiver<()>>>,
    }

    impl SidecarConnector for BlockingReopenConnector {
        fn connect(&self, _plan: &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError> {
            if let Some(sidecar) = lock(&self.first).take() {
                let client: Arc<dyn SidecarClient> = sidecar;
                return Ok(client);
            }
            if let Some(started) = lock(&self.started).take() {
                let _started = started.send(());
            }
            if let Some(release) = lock(&self.release).take() {
                let _released = release.recv();
            }
            let sidecar = lock(&self.second)
                .take()
                .expect("the reconnect connector returns one sidecar per call");
            let client: Arc<dyn SidecarClient> = sidecar;
            Ok(client)
        }
    }

    fn spawn_reopen_handshake_responder(
        sidecar: Arc<Sidecar>,
        requests: Receiver<Request>,
        supports_browse_connect: bool,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            sidecar.dispatch_for_test(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: hello.request_id,
                body: Some(response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    supports_browse_connect,
                    ..Default::default()
                })),
            });
            let alloc_env = requests.recv().expect("alloc_env reaches the writer");
            sidecar.dispatch_for_test(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: alloc_env.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                })),
            });
        })
    }

    fn spawn_reopen_responder(
        sidecar: Arc<Sidecar>,
        requests: Receiver<Request>,
        supports_browse_connect: bool,
        frames: Arc<Mutex<Vec<&'static str>>>,
        stop: Arc<AtomicBool>,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            sidecar.dispatch_for_test(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: hello.request_id,
                body: Some(response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    supports_browse_connect,
                    ..Default::default()
                })),
            });
            let alloc_env = requests.recv().expect("alloc_env reaches the writer");
            sidecar.dispatch_for_test(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: alloc_env.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                })),
            });
            loop {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                match requests.recv_timeout(Duration::from_millis(5)) {
                    Ok(request) => {
                        let name = match request.body.as_ref() {
                            Some(request::Body::AllocConnect(_)) => "alloc_connect",
                            Some(request::Body::Connect(_)) => "connect",
                            Some(request::Body::BrowseConnect(_)) => "browse_connect",
                            _ => "other",
                        };
                        frames.lock_recover().push(name);
                        let reply = match request.body.as_ref() {
                            Some(request::Body::AllocConnect(_)) => {
                                response::Body::Operation(OperationResponse {
                                    success: true,
                                    connection_id: 1,
                                    ..Default::default()
                                })
                            }
                            Some(request::Body::BrowseConnect(_)) => {
                                response::Body::BrowseConnect(BrowseConnectResponse {
                                    success: true,
                                    complete: true,
                                    ..Default::default()
                                })
                            }
                            _ => response::Body::Operation(OperationResponse {
                                success: true,
                                ..Default::default()
                            }),
                        };
                        sidecar.dispatch_for_test(Response {
                            protocol_version: PROTOCOL_VERSION,
                            request_id: request.request_id,
                            body: Some(reply),
                        });
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        })
    }

    struct ReopenFixture {
        env_id: EnvId,
        dbc_id: DbcId,
        dbc: Arc<Connection>,
        started_rx: Receiver<()>,
        release_tx: Sender<()>,
        frames: Arc<Mutex<Vec<&'static str>>>,
        stop: Arc<AtomicBool>,
        responder: Option<std::thread::JoinHandle<()>>,
    }

    impl ReopenFixture {
        fn finish(&mut self) -> Vec<&'static str> {
            self.stop.store(true, Ordering::SeqCst);
            self.responder
                .take()
                .expect("reopen responder")
                .join()
                .expect("reopen responder thread");
            self.frames.lock_recover().clone()
        }
    }

    fn reopen_fixture(supports_browse_connect: bool) -> ReopenFixture {
        let (first, first_requests) = Sidecar::test_stub();
        let first = Arc::new(first);
        let (second, second_requests) = Sidecar::test_stub();
        let second = Arc::new(second);
        let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let connector = Arc::new(BlockingReopenConnector {
            first: Mutex::new(Some(Arc::clone(&first))),
            second: Mutex::new(Some(Arc::clone(&second))),
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(Some(release_rx)),
        });
        let connector: Arc<dyn SidecarConnector> = connector;
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("environment object");
        let first_responder =
            spawn_reopen_handshake_responder(Arc::clone(&first), first_requests, false);
        assert_eq!(
            env.establish_with_plan(reopen_plan())
                .expect("establish environment"),
            handles::EnvReady::Connected
        );
        first_responder.join().expect("first handshake responder");

        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(0)).expect("connection");
        let dbc = handles::get_dbc(dbc_id).expect("connection object");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while env.has_sidecar() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            !env.has_sidecar(),
            "the channel idle-closes before the reopen"
        );

        let frames = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let responder = spawn_reopen_responder(
            Arc::clone(&second),
            second_requests,
            supports_browse_connect,
            Arc::clone(&frames),
            Arc::clone(&stop),
        );
        ReopenFixture {
            env_id,
            dbc_id,
            dbc,
            started_rx,
            release_tx,
            frames,
            stop,
            responder: Some(responder),
        }
    }

    #[test]
    fn connect_cancelled_during_the_reopen_sends_no_alloc_connect_or_connect_frame() {
        let mut fixture = reopen_fixture(false);
        let dbc = Arc::clone(&fixture.dbc);
        let _window = fixture.dbc.begin_connect().expect("connect window");
        let handle = std::thread::spawn(move || connect_forwarded(&dbc, "DSN=mock;", false));
        fixture
            .started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the connect enters the reopen connector");
        assert!(
            fixture.dbc.connect_cancel().signal(),
            "a connect is in the window"
        );
        fixture.release_tx.send(()).expect("release the reopen");
        let return_code = handle.join().expect("connect thread");
        drop(_window);
        let frames = fixture.finish();
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(
            fixture
                .dbc
                .diags()
                .records()
                .first()
                .map(|record| record.state_str()),
            Some("HY008"),
            "a cancelled connect reports HY008"
        );
        assert!(
            frames.is_empty(),
            "a cancelled connect sends no alloc_connect or connect frame: {frames:?}"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(fixture.dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(fixture.env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn browse_connect_cancelled_during_the_reopen_sends_no_alloc_connect_or_browse_frame() {
        let mut fixture = reopen_fixture(true);
        let dbc = Arc::clone(&fixture.dbc);
        let _window = fixture.dbc.begin_connect().expect("connect window");
        let handle = std::thread::spawn(move || browse_connect(&dbc, "DSN=mock;"));
        fixture
            .started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the browse enters the reopen connector");
        assert!(
            fixture.dbc.connect_cancel().signal(),
            "a browse connect is in the window"
        );
        fixture.release_tx.send(()).expect("release the reopen");
        let outcome = handle.join().expect("browse thread");
        drop(_window);
        let frames = fixture.finish();
        assert!(
            matches!(outcome, BrowseConnectOutcome::Failed),
            "a cancelled browse connect fails"
        );
        assert_eq!(
            fixture
                .dbc
                .diags()
                .records()
                .first()
                .map(|record| record.state_str()),
            Some("HY008"),
            "a cancelled browse connect reports HY008"
        );
        assert!(
            frames.is_empty(),
            "a cancelled browse connect sends no alloc_connect or browse_connect frame: {frames:?}"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(fixture.dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(fixture.env_id.get())),
            SQL_SUCCESS
        );
    }
}
