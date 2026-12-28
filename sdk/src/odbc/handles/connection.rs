//! Connection handle.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};

use flex_odbc_proto::{
    DisconnectRequest, EndTranOperation, EndTranRequest, FreeConnectRequest, request, response,
    set_attribute_request,
};

use crate::oauth::ConnectCancel;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::odbc::attributes::AutocommitMirror;
use crate::odbc::auth::RefreshContext;
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::error::finish_dbc;
use crate::odbc::response::{map_end_tran_reply, request_failure};
use crate::odbc::sql_normalize::Normalizer;
use crate::odbc::{
    SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQLRETURN, SQLSMALLINT, SQLUSMALLINT,
};
use crate::odbc_info::InfoValue;
use crate::sync::MutexExt;

use super::env::Environment;
use super::ids::{DbcId, WireConnId};
use super::statement::Statement;

pub struct Connection {
    env: Arc<Environment>,
    /// This connection's registry token.
    handle: DbcId,
    /// The connection lifecycle state: connection id, open/browse state,
    /// ever-connected flag, session binding, OAuth2 state, and normalizer
    /// override, all behind one lock so transitions are observed atomically.
    lifecycle: Mutex<ConnectionLifecycle>,
    /// Statements allocated under this connection.
    statements: Mutex<HashMap<usize, Weak<Statement>>>,
    /// Explicit descriptors allocated under this connection.
    descriptors: Mutex<HashSet<usize>>,
    /// Host-local `SQLSetConnectAttr`/`SQLGetConnectAttr` state.
    attributes: crate::odbc::attributes::ConnectionAttributes,
    /// Serializes `SQLSetCursorName`'s connection-wide duplicate check and
    /// store, so two concurrent sets cannot both win. It is taken before the
    /// statement-id snapshot and any sibling statement lock; see
    /// [`super::Statement::set_cursor_name`].
    cursor_name_lock: Mutex<()>,
    /// The connect-in-progress window a DBC cancel observes (ADR 0009 §11).
    /// Kept separate from the lifecycle lock because it carries a condition
    /// variable and is shared with `RefreshContext`.
    connect: ConnectCancel,
    /// The per-connection cache of the two forwarded `SQLGetInfo` values that
    /// cannot change for a connection. Each slot fills on its own first
    /// successful reply and is cleared on disconnect and teardown.
    dbms_cache: Mutex<DbmsCache>,
    /// Forwarded connect attributes successfully set while not connected, in
    /// order, replayed when the DBC binds to a non-default session.
    pre_connect_attributes: Mutex<Vec<(crate::odbc::SQLINTEGER, set_attribute_request::Value)>>,
    /// The connection name and server name recorded at the last connect
    /// attempt (`SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, and
    /// `SQLGetInfo(SQL_DATA_SOURCE_NAME)`). Persists until the DBC is freed; a
    /// later connect attempt replaces it.
    identity: Mutex<ConnectionIdentity>,
    diags: DiagSink,
}

/// The lifecycle state of a connection handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectionState {
    /// No open connection and no browse sequence.
    Disconnected,
    /// A `SQLBrowseConnect` sequence is active; `connected` records whether
    /// the reply callback has already observed the completed connection.
    Browsing { connected: bool },
    /// The connection is open.
    Connected,
}

impl ConnectionState {
    fn is_connected(self) -> bool {
        matches!(self, Self::Connected | Self::Browsing { connected: true })
    }

    fn is_browsing(self) -> bool {
        matches!(self, Self::Browsing { .. })
    }

    fn mark_connected(&mut self) {
        *self = match *self {
            Self::Browsing { .. } => Self::Browsing { connected: true },
            Self::Connected | Self::Disconnected => Self::Connected,
        };
    }

    fn set_browsing(&mut self) {
        let connected = self.is_connected();
        *self = Self::Browsing { connected };
    }

    fn clear_browsing(&mut self) {
        if let Self::Browsing { connected } = *self {
            *self = if connected {
                Self::Connected
            } else {
                Self::Disconnected
            };
        }
    }

    fn take_connected(&mut self) -> bool {
        match *self {
            Self::Connected => {
                *self = Self::Disconnected;
                true
            }
            Self::Browsing { connected: true } => {
                *self = Self::Browsing { connected: false };
                true
            }
            Self::Disconnected | Self::Browsing { connected: false } => false,
        }
    }
}

/// The connection lifecycle fields updated by the connect, browse, and
/// disconnect transitions.
struct ConnectionLifecycle {
    /// Identifier assigned by the sidecar for this connection object.
    ///
    /// Re-allocated when an idle-closed channel is re-established.
    connection_id: WireConnId,
    state: ConnectionState,
    /// Set on the first successful connect and never cleared. The Windows DM
    /// probes host-owned `SQLGetInfo` values on an allocated-but-unconnected
    /// DBC; after a later disconnect the reference's `08003` still applies.
    ever_connected: bool,
    /// The driver-key session this connection is bound to; `None` uses the
    /// environment's default session.
    session: Option<Arc<super::env::Session>>,
    /// The connection's own normalizer when a connection-string/DSN
    /// `SqlDialect` override applied; `None` uses the bound session default.
    normalizer: Option<Arc<Normalizer>>,
    /// The token-cache partition this connection acquired an OAuth2 token for.
    /// A data call reporting `28000` evicts it so a new connect refreshes.
    oauth2_cache_key: Option<CacheKey>,
    /// The OAuth2 state a mid-session refresh needs (ADR 0009 decision 6).
    /// Cleared on disconnect; absent for a non-OAuth2 connection.
    refresh: Option<Arc<RefreshContext>>,
}

impl ConnectionLifecycle {
    /// Record a successful connect atomically: opened, ever-opened, normalizer
    /// override, OAuth2 cache key, then refresh context.
    fn complete_connect(
        &mut self,
        normalizer: Option<Arc<Normalizer>>,
        cache_key: Option<CacheKey>,
        refresh: Option<Arc<RefreshContext>>,
    ) {
        self.state.mark_connected();
        self.ever_connected = true;
        self.normalizer = normalizer;
        if let Some(key) = cache_key {
            self.oauth2_cache_key = Some(key);
        }
        if let Some(context) = refresh {
            self.refresh = Some(context);
        }
    }
}

/// The connection name and server name recorded at the last connect attempt.
#[derive(Default)]
struct ConnectionIdentity {
    name: String,
    server_name: String,
}

/// The cached `SQL_DBMS_NAME`, `SQL_DBMS_VER`, `SQL_TXN_CAPABLE`, and
/// `SQL_USER_NAME` values for one connection.
#[derive(Default)]
struct DbmsCache {
    name: Option<String>,
    version: Option<String>,
    txn_capable: Option<SQLUSMALLINT>,
    user_name: Option<String>,
}

impl Connection {
    #[cfg(test)]
    pub(crate) fn new(env: Arc<Environment>, handle: DbcId, connection_id: WireConnId) -> Self {
        Self::new_with_session(env, handle, connection_id, None)
    }

    #[cfg(test)]
    pub(crate) fn for_test(token: usize) -> Arc<Self> {
        Arc::new(Self::new(
            Arc::new(Environment::new()),
            DbcId::from(token),
            WireConnId::new(1),
        ))
    }

    pub(crate) fn new_with_session(
        env: Arc<Environment>,
        handle: DbcId,
        connection_id: WireConnId,
        session: Option<Arc<super::env::Session>>,
    ) -> Self {
        Self {
            env,
            handle,
            lifecycle: Mutex::new(ConnectionLifecycle {
                connection_id,
                state: ConnectionState::Disconnected,
                ever_connected: false,
                session,
                normalizer: None,
                oauth2_cache_key: None,
                refresh: None,
            }),
            statements: Mutex::new(HashMap::new()),
            descriptors: Mutex::new(HashSet::new()),
            attributes: crate::odbc::attributes::ConnectionAttributes::new(),
            cursor_name_lock: Mutex::new(()),
            connect: ConnectCancel::new(),
            dbms_cache: Mutex::new(DbmsCache::default()),
            pre_connect_attributes: Mutex::new(Vec::new()),
            identity: Mutex::new(ConnectionIdentity::default()),
            diags: DiagSink::new(),
        }
    }

    /// The session this connection is bound to, if explicitly bound.
    pub(crate) fn bound_session(&self) -> Option<Arc<super::env::Session>> {
        self.lifecycle.lock_recover().session.clone()
    }

    /// Bind (or rebind) this connection to a session.
    pub(crate) fn bind_session(&self, session: Option<Arc<super::env::Session>>) {
        self.lifecycle.lock_recover().session = session;
    }

    /// The session this connection's configuration and capabilities come from:
    /// its bound session, else the environment's default.
    pub(crate) fn effective_session(&self) -> Option<Arc<super::env::Session>> {
        if let Some(session) = self.bound_session() {
            return Some(session);
        }
        Some(self.env.default_session())
    }

    /// Record a successfully forwarded pre-connect attribute for replay.
    /// A repeated set replaces the recorded value in place; first-set order
    /// of distinct attributes is preserved.
    pub(crate) fn record_pre_connect_attribute(
        &self,
        attribute: crate::odbc::SQLINTEGER,
        value: set_attribute_request::Value,
    ) {
        let mut recorded = self.pre_connect_attributes.lock_recover();
        if let Some((_, recorded_value)) = recorded
            .iter_mut()
            .find(|(recorded_attribute, _)| *recorded_attribute == attribute)
        {
            *recorded_value = value;
        } else {
            recorded.push((attribute, value));
        }
    }

    /// The recorded pre-connect forwarded attributes, in first-set order.
    pub(crate) fn pre_connect_attributes(
        &self,
    ) -> Vec<(crate::odbc::SQLINTEGER, set_attribute_request::Value)> {
        self.pre_connect_attributes.lock_recover().clone()
    }

    /// Clear the recorded pre-connect attributes.
    pub(crate) fn clear_pre_connect_attributes(&self) {
        self.pre_connect_attributes.lock_recover().clear();
    }

    /// The bound session's advertised capabilities.
    pub(crate) fn capabilities(&self) -> crate::sidecar::SidecarCapabilities {
        self.effective_session()
            .map(|session| session.capabilities())
            .unwrap_or_default()
    }

    /// The bound session's auth capabilities.
    #[cfg(test)]
    pub(crate) fn auth_capabilities(&self) -> crate::odbc::auth::AuthCapabilities {
        self.capabilities().auth()
    }

    /// Whether the bound session's sidecar opted out of host normalization.
    pub(crate) fn supports_raw_sql(&self) -> bool {
        self.capabilities().supports_raw_sql
    }

    /// Whether the bound session's sidecar advertised transaction execution
    /// (`HelloResponse.supports_transactions`, bit 23 alone; ADR 0036).
    pub(crate) fn transaction_capable(&self) -> bool {
        self.capabilities().supports_transactions
    }

    /// Whether any live statement on this connection is in `SQL_NEED_DATA`.
    pub(crate) fn has_pending_need_data(&self) -> bool {
        let statements: Vec<Weak<Statement>> =
            self.statements.lock_recover().values().cloned().collect();
        statements.into_iter().any(|weak| {
            weak.upgrade().is_some_and(|stmt| {
                super::is_live(stmt.handle().get()) && stmt.has_data_at_execution()
            })
        })
    }

    /// Whether any live statement on this connection has a streamed-output
    /// parameter phase active.
    pub(crate) fn has_pending_streamed_phase(&self) -> bool {
        let statements: Vec<Weak<Statement>> =
            self.statements.lock_recover().values().cloned().collect();
        statements.into_iter().any(|weak| {
            weak.upgrade().is_some_and(|stmt| {
                super::is_live(stmt.handle().get()) && stmt.has_streamed_phase()
            })
        })
    }

    /// Whether any live statement on this connection has an asynchronous
    /// operation in flight.
    pub(crate) fn has_async_in_flight(&self) -> bool {
        let statements: Vec<Weak<Statement>> =
            self.statements.lock_recover().values().cloned().collect();
        statements.into_iter().any(|weak| {
            weak.upgrade().is_some_and(|stmt| {
                super::is_live(stmt.handle().get()) && stmt.has_async_in_flight()
            })
        })
    }

    /// The bound session's unimplemented functions.
    #[cfg(test)]
    pub(crate) fn unimplemented_functions(&self) -> Vec<String> {
        self.capabilities().unimplemented_names()
    }

    /// The bound session's installed `SQLGetInfo` override.
    pub(crate) fn info_override(&self, info_type: crate::odbc::SQLUSMALLINT) -> Option<InfoValue> {
        self.effective_session()
            .and_then(|session| session.info_override(info_type))
    }

    /// The bound session's hello advertisement for `info_type`.
    pub(crate) fn advertised_info(
        &self,
        info_type: crate::odbc::SQLUSMALLINT,
    ) -> Option<InfoValue> {
        self.effective_session()
            .and_then(|session| session.advertised_info(info_type))
    }

    /// The bound session's trace configuration.
    pub(crate) fn trace_config(&self) -> Option<Arc<crate::trace::TraceConfig>> {
        self.effective_session()
            .and_then(|session| session.trace_config())
    }

    /// The environment this connection belongs to.
    pub(crate) fn env(&self) -> &Arc<Environment> {
        &self.env
    }

    /// This connection's registry token.
    pub(crate) fn handle(&self) -> DbcId {
        self.handle
    }

    /// The sidecar-assigned connection identifier, or 0 when the environment
    /// is host-only.
    pub fn connection_id(&self) -> WireConnId {
        self.lifecycle.lock_recover().connection_id
    }

    /// Record the server-side connection assigned when a channel reopens.
    pub(crate) fn set_connection_id(&self, connection_id: WireConnId) {
        self.lifecycle.lock_recover().connection_id = connection_id;
    }

    /// Whether the connection is currently open.
    pub fn is_connected(&self) -> bool {
        self.lifecycle.lock_recover().state.is_connected()
    }

    /// Record that the connection opened.
    pub fn mark_connected(&self) {
        self.lifecycle.lock_recover().state.mark_connected();
    }

    /// Record a successful connect transition in one lock: opened, ever-opened,
    /// normalizer override, OAuth2 cache key, then refresh context.
    pub(crate) fn complete_connect(
        &self,
        normalizer: Option<Arc<Normalizer>>,
        cache_key: Option<CacheKey>,
        refresh: Option<Arc<RefreshContext>>,
    ) {
        self.lifecycle
            .lock_recover()
            .complete_connect(normalizer, cache_key, refresh);
    }

    /// Clear the open state, returning whether it was open.
    pub fn take_connected(&self) -> bool {
        self.lifecycle.lock_recover().state.take_connected()
    }

    /// Whether the connection has ever been open.
    pub fn has_ever_connected(&self) -> bool {
        self.lifecycle.lock_recover().ever_connected
    }

    /// Record that the connection has been open at least once.
    pub fn mark_ever_connected(&self) {
        self.lifecycle.lock_recover().ever_connected = true;
    }

    /// Statements allocated under this connection.
    pub(crate) fn statements(&self) -> &Mutex<HashMap<usize, Weak<Statement>>> {
        &self.statements
    }

    /// Explicit descriptors allocated under this connection.
    pub fn descriptors(&self) -> &Mutex<HashSet<usize>> {
        &self.descriptors
    }

    /// Host-local `SQLSetConnectAttr`/`SQLGetConnectAttr` state.
    pub fn attributes(&self) -> &crate::odbc::attributes::ConnectionAttributes {
        &self.attributes
    }

    /// Serializes `SQLSetCursorName`'s connection-wide duplicate check.
    pub fn cursor_name_lock(&self) -> &Mutex<()> {
        &self.cursor_name_lock
    }

    /// The connection's diagnostic sink.
    pub fn diags(&self) -> &DiagSink {
        &self.diags
    }

    /// The connection name recorded at the last connect attempt
    /// (`SQL_DIAG_CONNECTION_NAME`).
    pub fn connection_name(&self) -> String {
        self.identity.lock_recover().name.clone()
    }

    /// The server name recorded at the last connect attempt
    /// (`SQL_DIAG_SERVER_NAME` and `SQLGetInfo(SQL_DATA_SOURCE_NAME)`).
    pub fn server_name(&self) -> String {
        self.identity.lock_recover().server_name.clone()
    }

    /// Record the connection identity at the start of a connect attempt.
    pub(crate) fn set_connection_identity(&self, name: String, server_name: String) {
        let mut identity = self.identity.lock_recover();
        identity.name = name;
        identity.server_name = server_name;
    }

    /// Replace the recorded server name after DSN resolution.
    pub(crate) fn set_server_name(&self, server_name: String) {
        self.identity.lock_recover().server_name = server_name;
    }

    /// The normalizer this connection uses: its own override, else the bound
    /// session's default, else the `tsql` default.
    pub(crate) fn normalizer(&self) -> Arc<Normalizer> {
        let (override_normalizer, bound) = {
            let lifecycle = self.lifecycle.lock_recover();
            (lifecycle.normalizer.clone(), lifecycle.session.clone())
        };
        if let Some(normalizer) = override_normalizer {
            return normalizer;
        }
        bound
            .unwrap_or_else(|| self.env.default_session())
            .normalizer()
    }

    /// Best-effort release of a connection object before the host forgets it.
    ///
    /// A host-only connection (connection id 0, from a config-failed
    /// environment) has no sidecar session, so nothing is sent. Both sends
    /// discard their replies and run under the fixed teardown deadline, not the
    /// DBC connection timeout.
    pub(crate) fn release(&self) {
        self.attributes.reset_autocommit();
        self.clear_dbms_cache();
        self.clear_pre_connect_attributes();
        if self.connection_id().get() == 0 {
            return;
        }
        let env = &self.env;
        let session = env.session_for_dbc(self);
        let teardown_deadline = Some(super::TEARDOWN_TIMEOUT);
        if self.take_connected() {
            env.connection_disconnected_on(&session);
            let outcome = env.notify(
                "disconnect",
                self,
                |connection_id| request::Body::Disconnect(DisconnectRequest { connection_id }),
                teardown_deadline,
            );
            env.record_teardown_failure("disconnect", &outcome);
        }
        let outcome = env.notify(
            "free_connect",
            self,
            |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
            teardown_deadline,
        );
        env.record_teardown_failure("free_connect", &outcome);
    }

    /// Enter the connect window for this DBC.
    ///
    /// Returning `None` means a connect is already in progress; ODBC permits
    /// one connect per connection handle. The guard clears the window on every
    /// return, including an unwinding panic caught at the FFI boundary.
    pub(crate) fn begin_connect(&self) -> Option<ConnectWindowGuard<'_>> {
        if !self.connect.begin() {
            return None;
        }
        Some(ConnectWindowGuard(self))
    }

    /// The cancellation signal a DBC cancel observes.
    pub(crate) fn connect_cancel(&self) -> &ConnectCancel {
        &self.connect
    }

    /// Whether a `SQLBrowseConnect` sequence is active on this connection.
    pub(crate) fn browse_active(&self) -> bool {
        self.lifecycle.lock_recover().state.is_browsing()
    }

    /// Mark a `SQLBrowseConnect` sequence active.
    pub(crate) fn set_browse_active(&self) {
        self.lifecycle.lock_recover().state.set_browsing();
    }

    /// Clear the active `SQLBrowseConnect` sequence state.
    pub(crate) fn clear_browse_active(&self) {
        self.lifecycle.lock_recover().state.clear_browsing();
    }

    /// Forget any remembered cache partition (a pre-acquired token has none).
    pub(crate) fn clear_oauth2_cache_key(&self) {
        self.lifecycle.lock_recover().oauth2_cache_key = None;
    }

    /// Evict this connection's cached OAuth2 token after the data source
    /// rejected it, so the next connect acquires a fresh one.
    pub(crate) fn evict_oauth2_token(&self) {
        let key = self.lifecycle.lock_recover().oauth2_cache_key.take();
        if let Some(key) = key {
            TokenCache::global().evict(&key);
        }
    }

    /// Forget the OAuth2 refresh state (a disconnect or a new connect start).
    pub(crate) fn clear_refresh_context(&self) {
        self.lifecycle.lock_recover().refresh = None;
    }

    /// The OAuth2 refresh state for this connection, if it connected with
    /// OAuth2 and has not disconnected.
    pub(crate) fn refresh_context(&self) -> Option<Arc<RefreshContext>> {
        self.lifecycle.lock_recover().refresh.clone()
    }

    /// `SQLEndTran` for a connection scope.
    ///
    /// Validation order: `CompletionType` (`HY012`), connected (`08003`), a
    /// statement in `SQL_NEED_DATA` (`HY010`). A connection whose sidecar is
    /// not transaction-capable, or whose autocommit mirror is `On`, is the
    /// shipped local no-op success. Otherwise the commit or rollback is
    /// forwarded as `end_tran` on the connection-scoped request path under
    /// `SQL_ATTR_CONNECTION_TIMEOUT` (ADR 0036).
    pub fn end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        if completion_type != SQL_COMMIT && completion_type != SQL_ROLLBACK {
            self.diags.set(
                SqlState::InvalidTransactionOperationCode,
                0,
                format!("Invalid transaction operation code {completion_type}"),
            );
            return SQL_ERROR;
        }
        if !self.is_connected() {
            self.diags
                .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
            return SQL_ERROR;
        }
        if self.has_pending_need_data() {
            self.diags.set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: a statement is in SQL_NEED_DATA",
            );
            return SQL_ERROR;
        }
        if self.has_pending_streamed_phase() {
            self.diags.set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: a statement has a streamed output parameter available",
            );
            return SQL_ERROR;
        }
        if !self.transaction_capable() || self.attributes.autocommit() == AutocommitMirror::On {
            self.diags.clear();
            return SQL_SUCCESS;
        }
        self.forward_end_tran(completion_type)
    }

    /// Send `end_tran` for a manual-commit connection and map the reply with
    /// the dedicated ADR 0036 mapping.
    fn forward_end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        let operation = if completion_type == SQL_COMMIT {
            EndTranOperation::Commit
        } else {
            EndTranOperation::Rollback
        };
        let deadline = self.attributes.connection_timeout();
        match self.env.request_with_refresh(
            self,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: operation as i32,
                })
            },
            deadline,
        ) {
            Ok(response::Body::Operation(reply)) => map_end_tran_reply(&self.diags, &reply),
            Ok(_) => {
                self.diags
                    .unexpected_reply(SqlState::GeneralError, "end_tran");
                SQL_ERROR
            }
            Err(error) => finish_dbc(
                &self.diags,
                &self.env,
                self,
                Err(request_failure(
                    error,
                    SqlState::ConnectionTimeoutExpired,
                    SqlState::ConnectionFailureDuringTransaction,
                    " during end_tran",
                )),
            ),
        }
    }

    /// The cached `(SQL_DBMS_NAME, SQL_DBMS_VER)` pair, if both have been
    /// recorded on this connection.
    pub fn cached_dbms(&self) -> Option<(String, String)> {
        let cache = self.dbms_cache.lock_recover();
        match (&cache.name, &cache.version) {
            (Some(name), Some(version)) => Some((name.clone(), version.clone())),
            _ => None,
        }
    }

    /// Record a successful `SQL_DBMS_NAME`/`SQL_DBMS_VER` reply.
    pub fn cache_dbms(&self, name: &str, ver: &str) {
        let mut cache = self.dbms_cache.lock_recover();
        cache.name = Some(name.to_owned());
        cache.version = Some(ver.to_owned());
    }

    /// The cached `SQL_DBMS_NAME`, if a successful reply has recorded it.
    pub(crate) fn cached_dbms_name(&self) -> Option<String> {
        self.dbms_cache.lock_recover().name.clone()
    }

    /// The cached `SQL_DBMS_VER`, if a successful reply has recorded it.
    pub(crate) fn cached_dbms_version(&self) -> Option<String> {
        self.dbms_cache.lock_recover().version.clone()
    }

    /// Record a successful `SQL_DBMS_NAME` reply.
    pub(crate) fn cache_dbms_name(&self, name: &str) {
        self.dbms_cache.lock_recover().name = Some(name.to_owned());
    }

    /// Record a successful `SQL_DBMS_VER` reply.
    pub(crate) fn cache_dbms_version(&self, version: &str) {
        self.dbms_cache.lock_recover().version = Some(version.to_owned());
    }

    /// The cached `SQL_TXN_CAPABLE`, if a successful reply has recorded it.
    pub(crate) fn cached_txn_capable(&self) -> Option<SQLUSMALLINT> {
        self.dbms_cache.lock_recover().txn_capable
    }

    /// Record a successful `SQL_TXN_CAPABLE` reply.
    pub(crate) fn cache_txn_capable(&self, value: SQLUSMALLINT) {
        self.dbms_cache.lock_recover().txn_capable = Some(value);
    }

    /// The cached `SQL_USER_NAME`, if a successful reply has recorded it.
    pub(crate) fn cached_user_name(&self) -> Option<String> {
        self.dbms_cache.lock_recover().user_name.clone()
    }

    /// Record a successful `SQL_USER_NAME` reply.
    pub(crate) fn cache_user_name(&self, user_name: &str) {
        self.dbms_cache.lock_recover().user_name = Some(user_name.to_owned());
    }

    /// Drop the cached DBMS name/version, transaction capability, and user name
    /// (disconnect, teardown, reconnect, and transparent reopen).
    pub fn clear_dbms_cache(&self) {
        *self.dbms_cache.lock_recover() = DbmsCache::default();
    }
}

/// Clears a connection's connect window when the connect call returns.
pub(crate) struct ConnectWindowGuard<'a>(&'a Connection);

impl Drop for ConnectWindowGuard<'_> {
    fn drop(&mut self) {
        self.0.connect.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::Connection;
    use crate::error::IpcError;
    use crate::odbc::attributes::AutocommitMirror;
    use crate::odbc::handles::env::Environment;
    use crate::odbc::handles::ids::{DbcId, WireConnId};
    use crate::odbc::handles::statement::{DataAtExecutionState, DataAtExecutionTarget};
    use crate::odbc::handles::{self, EnvReady};
    use crate::odbc::{
        SQL_AUTOCOMMIT_OFF, SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
    };
    use crate::sidecar::SidecarConnector;
    use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};
    use crate::transport::GrpcClientPlan;
    use flex_odbc_proto::{
        EndTranOperation, HelloResponse, OperationResponse, OperationStatus, request, response,
    };
    use std::sync::Arc;

    fn plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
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
        }
    }

    fn connected_dbc(
        supports_transactions: bool,
    ) -> (
        Arc<Connection>,
        Arc<FakeSidecarClient>,
        handles::EnvId,
        handles::DbcId,
    ) {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(response::Body::Hello(HelloResponse {
            version: crate::ipc::PROTOCOL_VERSION,
            supports_transactions,
            ..Default::default()
        }));
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.mark_connected();
        (dbc, client, env_id, dbc_id)
    }

    fn end_tran_requests(client: &FakeSidecarClient) -> Vec<(u64, i32)> {
        client
            .requests()
            .into_iter()
            .filter_map(|(_, body)| match body {
                request::Body::EndTran(end_tran) => {
                    Some((end_tran.connection_id, end_tran.operation))
                }
                _ => None,
            })
            .collect()
    }

    fn operation(status: OperationStatus, success: bool) -> response::Body {
        response::Body::Operation(OperationResponse {
            success,
            status: status as i32,
            ..Default::default()
        })
    }

    #[test]
    fn dbms_cache_set_reuse_and_clear() {
        let connection = Connection::new(
            Arc::new(Environment::new()),
            DbcId::from(1),
            WireConnId::new(1),
        );
        assert_eq!(connection.cached_dbms(), None);

        connection.cache_dbms("Microsoft SQL Server", "16.00.4245");
        assert_eq!(
            connection.cached_dbms(),
            Some(("Microsoft SQL Server".to_owned(), "16.00.4245".to_owned()))
        );
        // A second read reuses the stored value.
        assert_eq!(
            connection.cached_dbms(),
            Some(("Microsoft SQL Server".to_owned(), "16.00.4245".to_owned()))
        );

        connection.clear_dbms_cache();
        assert_eq!(connection.cached_dbms(), None);
    }

    #[test]
    fn end_tran_is_a_local_noop_without_the_execution_capability_or_with_mirror_on() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(false);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert!(end_tran_requests(&client).is_empty());

        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        assert_eq!(dbc.end_tran(SQL_ROLLBACK), SQL_SUCCESS);
        assert!(end_tran_requests(&client).is_empty());
    }

    #[test]
    fn end_tran_forwards_commit_and_rollback_when_capable_and_manual_commit() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        client.push_reply(operation(OperationStatus::Success, true));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_SUCCESS);
        client.push_reply(operation(OperationStatus::Success, true));
        assert_eq!(dbc.end_tran(SQL_ROLLBACK), SQL_SUCCESS);
        assert_eq!(
            end_tran_requests(&client),
            vec![
                (1, EndTranOperation::Commit as i32),
                (1, EndTranOperation::Rollback as i32),
            ]
        );
    }

    #[test]
    fn end_tran_forwards_when_the_mirror_is_unknown() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit_unknown();
        client.push_reply(operation(OperationStatus::Success, true));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran_requests(&client).len(), 1);
    }

    #[test]
    fn end_tran_maps_warning_and_failure_replies() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        client.push_reply(operation(OperationStatus::SuccessWithInfo, true));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_SUCCESS_WITH_INFO);
        assert_eq!(dbc.diags().records()[0].state_str(), "01000");

        client.push_reply(response::Body::Operation(OperationResponse {
            success: false,
            status: OperationStatus::Error as i32,
            sql_state: "40001".to_owned(),
            error_message: "conflict".to_owned(),
            ..Default::default()
        }));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "40001");
    }

    #[test]
    fn end_tran_unexpected_reply_is_hy000() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        client.push_reply(response::Body::Attribute(Default::default()));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HY000");
    }

    #[test]
    fn end_tran_maps_timeout_cancel_and_transport_failures() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);

        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HYT01");

        client.push_failure(IpcError::Cancelled);
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HY008");

        client.push_failure(IpcError::Closed);
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "08007");
        assert_eq!(client.shutdown_count(), 1);
    }

    #[test]
    fn end_tran_validates_completion_type_and_connection_state() {
        let (dbc, client, _env_id, _dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        assert_eq!(dbc.end_tran(2), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HY012");
        assert!(end_tran_requests(&client).is_empty());

        let (unconnected, client, _env_id, _dbc_id) = connected_dbc(true);
        unconnected.take_connected();
        unconnected
            .attributes()
            .record_autocommit(SQL_AUTOCOMMIT_OFF);
        assert_eq!(unconnected.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(unconnected.diags().records()[0].state_str(), "08003");
        assert!(end_tran_requests(&client).is_empty());
    }

    #[test]
    fn end_tran_is_hy010_while_a_statement_is_in_need_data() {
        let (dbc, client, _env_id, dbc_id) = connected_dbc(true);
        dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_OFF);
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        stmt.begin_data_at_execution(DataAtExecutionState::new(
            DataAtExecutionTarget::Direct("select ?".to_owned()),
            Vec::new(),
            vec![1],
        ));
        assert_eq!(dbc.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HY010");
        assert!(end_tran_requests(&client).is_empty());
    }

    #[test]
    fn transaction_capability_uses_bit_23_alone() {
        let (dbc, _client, _env_id, _dbc_id) = connected_dbc(true);
        assert!(dbc.transaction_capable());
        let (dbc, _client, _env_id, _dbc_id) = connected_dbc(false);
        assert!(!dbc.transaction_capable());
    }

    fn unconnected_connection() -> Connection {
        Connection::new(
            Arc::new(Environment::new()),
            DbcId::from(1),
            WireConnId::new(1),
        )
    }

    #[test]
    fn record_pre_connect_attribute_dedups_and_keeps_the_latest_value() {
        use flex_odbc_proto::set_attribute_request::Value;

        let connection = unconnected_connection();
        connection.record_pre_connect_attribute(102, Value::Integer(1));
        connection.record_pre_connect_attribute(102, Value::Integer(0));
        assert_eq!(
            connection.pre_connect_attributes(),
            vec![(102, Value::Integer(0))]
        );
    }

    #[test]
    fn record_pre_connect_attribute_keeps_first_set_order_and_updates_in_place() {
        use flex_odbc_proto::set_attribute_request::Value;

        let connection = unconnected_connection();
        connection.record_pre_connect_attribute(102, Value::Integer(1));
        connection.record_pre_connect_attribute(103, Value::Integer(2));
        connection.record_pre_connect_attribute(102, Value::Integer(3));
        assert_eq!(
            connection.pre_connect_attributes(),
            vec![(102, Value::Integer(3)), (103, Value::Integer(2)),]
        );
    }

    #[test]
    fn clear_pre_connect_attributes_empties_a_deduplicated_record() {
        use flex_odbc_proto::set_attribute_request::Value;

        let connection = unconnected_connection();
        connection.record_pre_connect_attribute(102, Value::Integer(1));
        connection.record_pre_connect_attribute(102, Value::Integer(2));
        connection.record_pre_connect_attribute(103, Value::Integer(3));
        connection.clear_pre_connect_attributes();
        assert!(connection.pre_connect_attributes().is_empty());
    }
}
