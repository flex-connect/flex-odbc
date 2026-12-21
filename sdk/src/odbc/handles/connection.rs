//! Connection handle.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use flex_odbc_proto::{DisconnectRequest, FreeConnectRequest, request};

use crate::oauth::ConnectCancel;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::odbc::auth::RefreshContext;
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::sql_normalize::{Normalizer, SqlDialect};
use crate::odbc::{
    SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQLRETURN, SQLSMALLINT, SQLUSMALLINT,
};
use crate::sync::MutexExt;

use super::ids::{EnvId, WireConnId};

pub struct Connection {
    env: EnvId,
    /// Identifier assigned by the sidecar for this connection object.
    ///
    /// Re-allocated when an idle-closed channel is re-established.
    connection_id: AtomicU64,
    /// Statements allocated under this connection.
    statements: Mutex<HashSet<usize>>,
    /// Explicit descriptors allocated under this connection.
    descriptors: Mutex<HashSet<usize>>,
    connected: AtomicBool,
    /// Set on the first successful connect and never cleared. The Windows DM
    /// probes host-owned `SQLGetInfo` values on an allocated-but-unconnected
    /// DBC; after a later disconnect the reference's `08003` still applies.
    ever_connected: AtomicBool,
    /// Host-local `SQLSetConnectAttr`/`SQLGetConnectAttr` state.
    attributes: crate::odbc::attributes::ConnectionAttributes,
    /// Serializes `SQLSetCursorName`'s connection-wide duplicate check and
    /// store, so two concurrent sets cannot both win. It is taken before the
    /// statement-id snapshot and any sibling statement lock; see
    /// [`super::Statement::set_cursor_name`].
    cursor_name_lock: Mutex<()>,
    /// The token-cache partition this connection acquired an OAuth2 token for.
    /// A data call reporting `28000` evicts it so a new connect refreshes.
    oauth2_cache_key: Mutex<Option<CacheKey>>,
    /// The OAuth2 state a mid-session refresh needs (ADR 0009 decision 6).
    /// Cleared on disconnect; absent for a non-OAuth2 connection.
    refresh: Mutex<Option<Arc<RefreshContext>>>,
    /// The connect-in-progress window a DBC cancel observes (ADR 0009 §11).
    connect: ConnectCancel,
    /// The per-connection cache of the two forwarded `SQLGetInfo` values that
    /// cannot change for a connection. Each slot fills on its own first
    /// successful reply and is cleared on disconnect and teardown.
    dbms_cache: Mutex<DbmsCache>,
    /// The connection's own normalizer when a connection-string/DSN
    /// `SqlDialect` override applied; `None` uses the environment default.
    normalizer: Mutex<Option<Arc<Normalizer>>>,
    /// The connection name and server name recorded at the last connect
    /// attempt (`SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, and
    /// `SQLGetInfo(SQL_DATA_SOURCE_NAME)`). Persists until the DBC is freed; a
    /// later connect attempt replaces it.
    identity: Mutex<ConnectionIdentity>,
    diags: DiagSink,
}

/// The connection name and server name recorded at the last connect attempt.
#[derive(Default)]
struct ConnectionIdentity {
    name: String,
    server_name: String,
}

/// The cached `SQL_DBMS_NAME`, `SQL_DBMS_VER`, and `SQL_TXN_CAPABLE` values
/// for one connection.
#[derive(Default)]
struct DbmsCache {
    name: Option<String>,
    version: Option<String>,
    txn_capable: Option<SQLUSMALLINT>,
}

impl Connection {
    pub(super) fn new(env: EnvId, connection_id: WireConnId) -> Self {
        Self {
            env,
            connection_id: AtomicU64::new(connection_id.get()),
            statements: Mutex::new(HashSet::new()),
            descriptors: Mutex::new(HashSet::new()),
            connected: AtomicBool::new(false),
            ever_connected: AtomicBool::new(false),
            attributes: crate::odbc::attributes::ConnectionAttributes::new(),
            cursor_name_lock: Mutex::new(()),
            oauth2_cache_key: Mutex::new(None),
            refresh: Mutex::new(None),
            connect: ConnectCancel::new(),
            dbms_cache: Mutex::new(DbmsCache::default()),
            normalizer: Mutex::new(None),
            identity: Mutex::new(ConnectionIdentity::default()),
            diags: DiagSink::new(),
        }
    }

    /// The environment this connection belongs to.
    pub fn env(&self) -> EnvId {
        self.env
    }

    /// The sidecar-assigned connection identifier, or 0 when the environment
    /// is host-only.
    pub fn connection_id(&self) -> WireConnId {
        WireConnId::new(self.connection_id.load(Ordering::Acquire))
    }

    /// Record the server-side connection assigned when a channel reopens.
    pub(crate) fn set_connection_id(&self, connection_id: WireConnId) {
        self.connection_id
            .store(connection_id.get(), Ordering::Release);
    }

    /// Whether the connection is currently open.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Record that the connection opened.
    pub fn mark_connected(&self) {
        self.connected.store(true, Ordering::Release);
    }

    /// Clear the open state, returning whether it was open.
    pub fn take_connected(&self) -> bool {
        self.connected.swap(false, Ordering::AcqRel)
    }

    /// Whether the connection has ever been open.
    pub fn has_ever_connected(&self) -> bool {
        self.ever_connected.load(Ordering::Acquire)
    }

    /// Record that the connection has been open at least once.
    pub fn mark_ever_connected(&self) {
        self.ever_connected.store(true, Ordering::Release);
    }

    /// Statements allocated under this connection.
    pub fn statements(&self) -> &Mutex<HashSet<usize>> {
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

    /// The normalizer this connection uses: its own override, else the
    /// environment's default, else the `tsql` default.
    pub(crate) fn normalizer(&self) -> Arc<Normalizer> {
        if let Some(normalizer) = self.normalizer.lock_recover().clone() {
            return normalizer;
        }
        if let Some(env) = super::registry::get_env(self.env) {
            return env.normalizer();
        }
        Arc::new(Normalizer::for_dialect(SqlDialect::Tsql))
    }

    /// Install (or clear) the connection's `SqlDialect` override.
    pub(crate) fn set_normalizer(&self, normalizer: Option<Arc<Normalizer>>) {
        *self.normalizer.lock_recover() = normalizer;
    }

    /// Best-effort release of a connection object before the host forgets it.
    ///
    /// A host-only connection (connection id 0, from a config-failed
    /// environment) has no sidecar session, so nothing is sent. Both sends
    /// discard their replies and run under the fixed teardown deadline, not the
    /// DBC connection timeout.
    pub(crate) fn release(&self) {
        self.clear_dbms_cache();
        if self.connection_id().get() == 0 {
            return;
        }
        let Some(env) = super::registry::get_env(self.env) else {
            return;
        };
        let teardown_deadline = Some(super::TEARDOWN_TIMEOUT);
        if self.take_connected() {
            env.connection_disconnected();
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

    /// Remember the cache partition of the token acquired for this connect.
    pub(crate) fn remember_oauth2_cache_key(&self, key: CacheKey) {
        *self.oauth2_cache_key.lock_recover() = Some(key);
    }

    /// Forget any remembered cache partition (a pre-acquired token has none).
    pub(crate) fn clear_oauth2_cache_key(&self) {
        *self.oauth2_cache_key.lock_recover() = None;
    }

    /// Evict this connection's cached OAuth2 token after the data source
    /// rejected it, so the next connect acquires a fresh one.
    pub(crate) fn evict_oauth2_token(&self) {
        let key = self.oauth2_cache_key.lock_recover().take();
        if let Some(key) = key {
            TokenCache::global().evict(&key);
        }
    }

    /// Remember the OAuth2 refresh state a successful connect established.
    pub(crate) fn remember_refresh_context(&self, context: Arc<RefreshContext>) {
        *self.refresh.lock_recover() = Some(context);
    }

    /// Forget the OAuth2 refresh state (a disconnect or a new connect start).
    pub(crate) fn clear_refresh_context(&self) {
        *self.refresh.lock_recover() = None;
    }

    /// The OAuth2 refresh state for this connection, if it connected with
    /// OAuth2 and has not disconnected.
    pub(crate) fn refresh_context(&self) -> Option<Arc<RefreshContext>> {
        self.refresh.lock_recover().clone()
    }

    /// `SQLEndTran` for a connection scope.
    ///
    /// The host is autocommit-only, so a connected connection has no active
    /// transaction and either valid `CompletionType` is a documented no-op
    /// success. A never-connected or disconnected connection is `08003`; an
    /// invalid completion type is `HY012` and is checked first.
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
        self.diags.clear();
        SQL_SUCCESS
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

    /// Drop the cached DBMS name/version and transaction capability (disconnect
    /// and teardown).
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
    use crate::odbc::handles::ids::{EnvId, WireConnId};

    #[test]
    fn dbms_cache_set_reuse_and_clear() {
        let connection = Connection::new(EnvId::from(1), WireConnId::new(1));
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
}
