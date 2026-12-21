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
    AllocConnectRequest, AuthMaterial, ConnectRequest, OAuth2Provider, OperationResponse, request,
    response,
};

use crate::connstr::ConnectionString;
use crate::error::{ConfigError, IpcError};
use crate::oauth::ConnectCancel;
use crate::oauth::cache::CacheKey;
use crate::odbc::auth;
use crate::odbc::diag::{SqlState, unexpected_reply_message};
use crate::odbc::error::{Fate, OdbcError, SqlOk, finish};
use crate::odbc::handles::{self, Connection, DbcId, EnvId, WireConnId};
use crate::odbc::sql_normalize::{Normalizer, SqlDialect};
use crate::odbc::*;
use crate::sidecar::env_handshake_deadline;

use super::response::{handle_operation, operation_succeeded, request_failure};

pub(in crate::odbc) use super::setup_glue::plan_connect;
#[cfg(windows)]
pub use super::setup_glue::{HostConnectionTester, HostEnumerator};

/// What the completion mode decided before the connection is opened.
pub(in crate::odbc) enum ConnectPlan {
    /// Forward the application string and echo the phase-3a completion.
    Raw,
    /// Forward and echo this completed prompt string.
    Completed(String),
    /// The user cancelled a prompt.
    Cancel,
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
    record_connection_identity(dbc, connection_string);
    if let Some(return_code) = connect_precheck(dbc) {
        return (return_code, None);
    }

    if connection_string.trim().is_empty() {
        dbc.diags().set(
            SqlState::UnableToConnect,
            0,
            "The connection string is empty",
        );
        return (SQL_ERROR, None);
    }

    let completed = super::setup_glue::resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    if completed.is_some() {
        update_server_name(dbc, forwarded);
    }
    let return_code = connect_forwarded(dbc, forwarded, allow_interactive);
    (return_code, completed)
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

/// The checks that must precede a prompt or a forwarded request: a stored
/// configuration failure, an already-open connection, and a missing
/// environment.
pub(super) fn connect_precheck(dbc: &Connection) -> Option<SQLRETURN> {
    let error = connect_precheck_error(dbc)?;
    dbc.diags()
        .set(error.state, error.native, error.message.as_ref());
    Some(SQL_ERROR)
}

/// [`connect_precheck`] as a typed error without posting diagnostics.
pub(super) fn connect_precheck_error(dbc: &Connection) -> Option<OdbcError> {
    if let Some(env) = handles::get_env(dbc.env())
        && let Some(failure) = env.config_failure()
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
    if handles::get_env(dbc.env()).is_none() {
        return Some(OdbcError::new(
            SqlState::UnableToConnect,
            0,
            "The environment is not available",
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

/// A newly allocated connection handle and its successful outcome.
pub(crate) struct AllocatedConnection {
    pub(crate) id: DbcId,
    pub(crate) outcome: SqlOk,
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
                Ok(AllocatedConnection {
                    id,
                    outcome: SqlOk::Success,
                })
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
                    Ok(AllocatedConnection { id, outcome })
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
            let sql_state = if error.is_server_failure() {
                SqlState::GeneralError
            } else if error.is_auth_failure() {
                SqlState::CommunicationLinkFailure
            } else {
                SqlState::UnableToConnect
            };
            let fate = if error.transport_applied_fate() {
                Fate::None
            } else {
                Fate::ShutdownTransport
            };
            let message = format!("Sidecar communication failed: {error}");
            Err(AllocConnectError::Failed(OdbcError {
                state: sql_state,
                native: 0,
                message: Cow::Owned(message),
                source: Some(Box::new(error)),
                fate,
            }))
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
    let Some(env) = handles::get_env(dbc.env()) else {
        dbc.diags().set(
            SqlState::UnableToConnect,
            0,
            "The environment is not available",
        );
        return SQL_ERROR;
    };
    // An idle-closed channel is reopened before its capability bits are read
    // and before the connect frames are sent. A failed reopen is the
    // establish-time classification on this entrypoint.
    if let Err(return_code) = ensure_connect_sidecar(dbc, &env, login_deadline) {
        return return_code;
    }
    let capabilities = env.auth_capabilities();
    dbc.clear_oauth2_cache_key();
    dbc.clear_refresh_context();
    // A DBC cancel signals this window; the host-side consent and token waits
    // observe it, and it is re-checked before every pre-connect frame
    // (ADR 0009 decision 11).
    let cancel = dbc.connect_cancel();

    // An unparseable connection string keeps the legacy path; it carries no
    // family the host can infer and no `SqlDialect` override.
    let parsed = ConnectionString::parse(forwarded).ok();
    let dialect_override = match sql_dialect_override(parsed.as_ref()) {
        Ok(dialect) => dialect,
        Err(error) => {
            dbc.diags()
                .set(SqlState::DriverDoesNotSupportFunction, 0, error.to_string());
            return SQL_ERROR;
        }
    };
    let wire_connection = ConnectionString::parse_lenient(forwarded);
    let inferred = match parsed.as_ref() {
        Some(connection_string) => match auth::infer_family(connection_string) {
            Ok(family) => family,
            Err(error) => {
                dbc.diags().set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        },
        None => auth::Family::Anonymous,
    };

    let input = ConnectAuthInput {
        parsed: parsed.as_ref(),
        wire_connection: &wire_connection,
        inferred,
    };
    let selection =
        match resolve_auth_selection(dbc, &env, capabilities, &input, login_deadline, cancel) {
            Ok(selection) => selection,
            Err(return_code) => return return_code,
        };
    let connect_auth = match build_connect_auth(
        dbc,
        &env,
        capabilities,
        selection,
        parsed.as_ref(),
        allow_interactive,
    ) {
        Ok(auth) => auth,
        Err(return_code) => return return_code,
    };

    // A cancel during the host-side consent or token wait abandons the connect
    // here: no `connect` request is sent (ADR 0009 decision 11).
    if cancel.is_cancelled() {
        dbc.diags()
            .set(SqlState::OperationCanceled, 0, "Operation canceled");
        return SQL_ERROR;
    }

    send_connect(
        dbc,
        &env,
        &wire_connection,
        connect_auth,
        login_deadline,
        dialect_override,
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

/// Reopen an idle-closed sidecar channel before the connect frames.
fn ensure_connect_sidecar(
    dbc: &Connection,
    env: &handles::Environment,
    login_deadline: Option<Duration>,
) -> Result<(), SQLRETURN> {
    if let Err(error) = env.ensure_sidecar(login_deadline) {
        // A relaunch that failed because its launch configuration is unusable
        // (the executable vanished or is no longer startable) is the stored
        // decision-4 `IM001`, never the transport `08001`. A genuine transport
        // re-establish failure has no stored config failure and keeps `08001`.
        if matches!(error, IpcError::Reestablish(_))
            && let Some(failure) = env.config_failure()
        {
            dbc.diags().set(failure.sql_state, 0, failure.message);
            return Err(SQL_ERROR);
        }
        return Err(finish(
            dbc.diags(),
            env,
            Err(request_failure(
                error,
                SqlState::UnableToConnect,
                SqlState::UnableToConnect,
                "",
            )),
        ));
    }
    Ok(())
}

/// The parsed connection-string views used to resolve the connect auth family.
struct ConnectAuthInput<'a> {
    parsed: Option<&'a ConnectionString>,
    wire_connection: &'a ConnectionString,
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
) -> Result<auth::Selection, SQLRETURN> {
    let mut selection = auth::Selection::Family(input.inferred);
    if !capabilities.sends_auth_config() {
        return Ok(selection);
    }
    if cancel.is_cancelled() {
        dbc.diags()
            .set(SqlState::OperationCanceled, 0, "Operation canceled");
        return Err(SQL_ERROR);
    }
    let auth_is_structured = capabilities.sends_connect_auth() && input.parsed.is_some();
    let wire_string = auth::wire_connection_string(input.wire_connection, auth_is_structured);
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
                dbc.diags().set_reply(
                    &reply.diagnostics,
                    crate::odbc::diag::DiagRecord::new(state, 0, message),
                    SQL_ERROR,
                );
                return Err(SQL_ERROR);
            }
            match auth::merge_selection(input.inferred, &reply) {
                Ok(merged) => selection = merged,
                Err(error) => {
                    dbc.diags().set(error.sql_state, 0, error.message);
                    return Err(SQL_ERROR);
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
            dbc.diags().set(SqlState::OperationCanceled, 0, message);
            return Err(SQL_ERROR);
        }
        Ok(_) => {
            dbc.diags()
                .unexpected_reply(SqlState::GeneralError, "auth_config");
            return Err(SQL_ERROR);
        }
        Err(error) => {
            let transport_state = if error.is_auth_failure() {
                SqlState::CommunicationLinkFailure
            } else {
                SqlState::UnableToConnect
            };
            return Err(finish(
                dbc.diags(),
                env,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    transport_state,
                    " during auth_config",
                )),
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
    env: &handles::Environment,
    capabilities: auth::AuthCapabilities,
    selection: auth::Selection,
    parsed: Option<&ConnectionString>,
    allow_interactive: bool,
) -> Result<ConnectAuth, SQLRETURN> {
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
                    dbc.diags().set(
                        SqlState::DriverDoesNotSupportFunction,
                        0,
                        format!(
                            "The sidecar does not support {} authentication",
                            family.name()
                        ),
                    );
                    return Err(SQL_ERROR);
                }
                None
            } else if family == auth::Family::Integrated {
                // The completion mode is the whole policy: the sidecar owns the
                // SSPI exchange and the identity (ADR 0011 decisions 2 and 5).
                Some(auth::integrated_material(allow_interactive))
            } else {
                match parsed {
                    Some(connection_string) => {
                        match auth::build_validated_material(family, connection_string) {
                            Ok(material) => Some(material),
                            Err(error) => {
                                dbc.diags().set(error.sql_state, 0, error.message);
                                return Err(SQL_ERROR);
                            }
                        }
                    }
                    None => None,
                }
            }
        }
        auth::Selection::OAuth2Acquire(provider) => {
            if !capabilities.sends_connect_auth() || !capabilities.sends_auth_config() {
                dbc.diags().set(
                    SqlState::DriverDoesNotSupportFunction,
                    0,
                    "The sidecar does not support OAuth2 authentication",
                );
                return Err(SQL_ERROR);
            }
            let cancel = dbc.connect_cancel();
            let (material, key, context) =
                match acquire_oauth2(dbc, parsed, &provider, allow_interactive, cancel) {
                    Ok(acquisition) => acquisition,
                    Err(error) => return Err(finish(dbc.diags(), env, Err(error))),
                };
            cache_key = key;
            refresh_context = Some(context);
            Some(material)
        }
    };
    Ok((auth, cache_key, refresh_context))
}

/// Send the `connect` request and record the connected and auth state.
fn send_connect(
    dbc: &Connection,
    env: &handles::Environment,
    wire_connection: &ConnectionString,
    connect_auth: ConnectAuth,
    login_deadline: Option<Duration>,
    dialect_override: Option<SqlDialect>,
) -> SQLRETURN {
    let (auth, cache_key, refresh_context) = connect_auth;
    let wire_string = auth::wire_connection_string(wire_connection, auth.is_some());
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
                dbc.mark_connected();
                env.connection_connected();
            }
        },
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            dbc.mark_ever_connected();
            dbc.set_normalizer(
                dialect_override.map(|dialect| Arc::new(Normalizer::for_dialect(dialect))),
            );
            if let Some(key) = cache_key {
                dbc.remember_oauth2_cache_key(key);
            }
            if let Some(context) = refresh_context {
                dbc.remember_refresh_context(std::sync::Arc::new(context));
            }
            let return_code = handle_operation(dbc.diags(), &operation);
            let outcome = if return_code == SQL_SUCCESS_WITH_INFO {
                SqlOk::WithInfo(dbc.diags().records())
            } else {
                SqlOk::Success
            };
            finish(dbc.diags(), env, Ok(outcome))
        }
        Ok(response::Body::Operation(operation)) => {
            // A token the sidecar rejected must not be served from the cache
            // to the next connect.
            if operation.sql_state == auth::STATE_AUTHORIZATION
                && let Some(key) = cache_key
            {
                crate::oauth::cache::TokenCache::global().evict(&key);
            }
            handle_operation(dbc.diags(), &operation)
        }
        Ok(_) => {
            dbc.diags()
                .unexpected_reply(SqlState::UnableToConnect, "connect");
            SQL_ERROR
        }
        Err(error) => {
            let transport_state = if error.is_auth_failure() {
                SqlState::CommunicationLinkFailure
            } else {
                SqlState::UnableToConnect
            };
            finish(
                dbc.diags(),
                env,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    transport_state,
                    "",
                )),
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
    let seams = handles::get_env(dbc.env())
        .map(|env| env.seams().clone())
        .unwrap_or_default();
    auth::oauth2_material(&explicit, provider, allow_interactive, Some(cancel), &seams)
        .map_err(OdbcError::from)
}

/// An empty connection string, used when the sidecar selects OAuth2 and the
/// application supplied no parseable family keys.
fn empty_connection_string() -> ConnectionString {
    ConnectionString::parse("").unwrap_or_default()
}

/// Post the environment's stored configuration failure on `dbc`, returning
/// whether there was one. A config-failed environment never spawned a sidecar,
/// so this check precedes every request and DSN resolution.
pub(in crate::odbc) fn report_config_failure(dbc: &Connection) -> bool {
    let Some(env) = handles::get_env(dbc.env()) else {
        return false;
    };
    match env.config_failure() {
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
pub(crate) fn free_test_connection(dbc_id: DbcId, env_id: EnvId) {
    if let Some(dbc) = handles::get_dbc(dbc_id) {
        dbc.release();
    }
    let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get()));
    free_test_environment(env_id);
}

#[cfg(windows)]
pub(crate) fn free_test_environment(env_id: EnvId) {
    if let Some(env) = handles::get_env(env_id) {
        env.dissolve(env_handshake_deadline());
    }
    let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get()));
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

    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::oauth::interactive::interactive_allowed;
    use crate::odbc::handles;
    use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
    use crate::sidecar::Sidecar;
    use crate::sync::MutexExt;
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
                let mut state = self.state.lock_recover();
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
                            supports_raw_sql: false,
                            supports_type_info: false,
                            supports_txn_capable: false,
                            supports_get_info_advertisement: false,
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
}
