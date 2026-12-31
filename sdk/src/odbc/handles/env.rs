//! Environment handle.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use flex_odbc_proto::{
    AllocConnectRequest, DisconnectRequest, EndTranOperation, EndTranRequest, FreeConnectRequest,
    FreeEnvRequest, FreeStmtRequest, GetInfoValue, SetEnvAttrRequest, request, response,
    zeroize_body,
};

use crate::config::{DriverConfig, RegistryLocation};
use crate::error::{
    ConfigError, EstablishOutcome, IpcError, ReestablishError, SidecarError, TransportError,
    classify,
};
use crate::launcher;
use crate::odbc::attributes::AutocommitMirror;
use crate::odbc::auth::{AuthCapabilities, Seams};
use crate::odbc::diag::{DiagRecord, DiagSink, SqlState, sidecar_communication_message};
use crate::odbc::info_error::InfoError;
use crate::odbc::response::{map_end_tran_reply, operation_succeeded, request_failure};
use crate::odbc::sql_normalize::{Normalizer, SqlDialect};
use crate::odbc::{
    SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_TC_NONE,
    SQLINTEGER, SQLRETURN, SQLSMALLINT, SQLUSMALLINT,
};
use crate::odbc_info::{InfoValue, advertised_info_values};
use crate::session::{CallDeadline, InFlight, QueuedRequest, QueuedRequests};
use crate::sidecar::{
    self, CancelOutcome, CancelTarget, EstablishFailure, GrpcSidecarConnector, NotifyOutcome,
    SidecarCapabilities, SidecarClient, SidecarConnector, TeardownFailureReporter,
};
use crate::transport::GrpcClientPlan;

use super::channel::{Active, Channel, Reopen, ReopenClaim, Reservation};
use super::connection::Connection;
use super::finish_dbc;
use super::ids::WireConnId;
use super::info::{post_info_error, txn_capable_value};
use super::{PoisonFlag, lock};

/// A driver-configuration failure discovered while allocating an environment.
///
/// The environment handle is still returned `SQL_SUCCESS`; the failure is
/// surfaced by the connect entrypoints on the connection handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFailure {
    pub sql_state: &'static str,
    pub message: String,
}

/// The outcome of establishing an environment's sidecar session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvReady {
    /// The sidecar session is installed and the environment is connected.
    Connected,
    /// The environment is host-only and carries the stored configuration
    /// failure for the connect entrypoints.
    HostOnly(ConfigFailure),
}

/// The cancel target a request body addresses, if any.
fn request_target(body: &request::Body) -> Option<CancelTarget> {
    InFlight::from_body(0, body, None).target()
}

/// Record a failed teardown notice on the environment's diagnostic sink.
fn record_teardown_diagnostic(diags: &DiagSink, frame: &str, error: &IpcError) {
    diags.set(
        SqlState::CommunicationLinkFailure,
        0,
        format!("The {frame} teardown notice failed: {error}"),
    );
}

/// Record a failed teardown notice on the environment's diagnostic sink and
/// stderr.
fn record_teardown_error(diags: &DiagSink, frame: &str, error: &IpcError) {
    record_teardown_diagnostic(diags, frame, error);
    crate::trace::warn(format_args!(
        "flex-odbc: the {frame} teardown notice failed: {error}"
    ));
}

/// Invoked when a deferred teardown notice is written, to update its owner's
/// orphan state: `Some(error)` is a failed write (record the orphan), `None`
/// is a successful write (clear the orphan it resolved).
pub(crate) type DeferredOrphanRecorder =
    Box<dyn Fn(&str, Option<&IpcError>) + Send + Sync + 'static>;

/// The kind of connection teardown notice recorded as an orphan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectionTeardownKind {
    /// A failed `disconnect` notice.
    Disconnect,
    /// A failed `free_connect` notice.
    FreeConnect,
}

/// Pending connection teardown orphans and freed connection ids for one
/// session.
#[derive(Default)]
struct ConnectionTeardownOrphans {
    /// Pending orphans in recorded order; for one connection id with both
    /// kinds pending, `Disconnect` precedes `FreeConnect`.
    pending: Vec<(u64, ConnectionTeardownKind)>,
    /// Connection ids whose `free_connect` has succeeded while a deferred
    /// `disconnect` notice for the same id was still outstanding. A late
    /// deferred `disconnect` failure for one is superseded and never recorded;
    /// the id is pruned once the last deferred `disconnect` resolves.
    freed: HashSet<u64>,
    /// Deferred `disconnect` notices queued and not yet written, per
    /// connection id. Bounds `freed` to the connections with a notice still in
    /// flight.
    deferred_disconnects: HashMap<u64, usize>,
}

/// One driver-key session: its channel, configuration snapshot, and
/// per-session protocol state.
pub(crate) struct Session {
    location_key: Mutex<String>,
    /// The channel and its idle-close lifecycle.
    channel: Arc<Channel>,
    /// The configuration failure that prevented spawning this session's
    /// sidecar, if any.
    config_failure: Mutex<Option<ConfigFailure>>,
    /// The `SQLGetInfo` overrides read with this driver key's configuration.
    info_overrides: Mutex<Vec<(SQLUSMALLINT, InfoValue)>>,
    /// The validated hello advertisement, kept across an idle close/reopen.
    advertised_info: Mutex<BTreeMap<SQLUSMALLINT, InfoValue>>,
    /// The default normalizer from this driver key's `SqlDialect`.
    normalizer: Mutex<Arc<Normalizer>>,
    /// The driver-owned call trace configuration read with this driver key's
    /// configuration.
    trace_config: Mutex<Option<Arc<crate::trace::TraceConfig>>>,
    next_request_id: AtomicU64,
    /// The launcher was released once, on free or drop.
    launcher_released: AtomicBool,
    is_default: bool,
    /// Failed connection teardown notices for this session, keyed by released
    /// server connection id.
    teardown_orphans: Mutex<ConnectionTeardownOrphans>,
    /// Requests registered before an idle-closed channel reopened, so a cancel
    /// during the reopen can trip them.
    queued: QueuedRequests,
}

impl Session {
    fn create(is_default: bool) -> Self {
        Self {
            location_key: Mutex::new(String::new()),
            channel: Arc::new(Channel::new()),
            config_failure: Mutex::new(None),
            info_overrides: Mutex::new(Vec::new()),
            advertised_info: Mutex::new(BTreeMap::new()),
            normalizer: Mutex::new(Arc::new(Normalizer::for_dialect(SqlDialect::Tsql))),
            trace_config: Mutex::new(None),
            next_request_id: AtomicU64::new(0),
            launcher_released: AtomicBool::new(false),
            is_default,
            teardown_orphans: Mutex::new(ConnectionTeardownOrphans::default()),
            queued: QueuedRequests::new(),
        }
    }

    /// Register a request queued before the channel reopened, so a cancel
    /// during the reopen trips it and the request sends no frame.
    pub(crate) fn enqueue_queued(&self, target: CancelTarget) -> QueuedRequest {
        self.queued.enqueue(target)
    }

    /// Trip every queued request `target` names; report whether any matched.
    pub(crate) fn cancel_queued(&self, target: CancelTarget) -> bool {
        self.queued.cancel(target)
    }

    /// Record a failed connection teardown notice orphan for this session.
    pub(crate) fn record_connection_teardown_orphan(
        &self,
        connection_id: u64,
        kind: ConnectionTeardownKind,
    ) {
        let mut state = lock(&self.teardown_orphans);
        if kind == ConnectionTeardownKind::Disconnect && state.freed.contains(&connection_id) {
            return;
        }
        if state.pending.contains(&(connection_id, kind)) {
            return;
        }
        match kind {
            ConnectionTeardownKind::Disconnect => {
                // For one connection id, `disconnect` precedes `free_connect`.
                if let Some(position) = state.pending.iter().position(|(id, existing)| {
                    *id == connection_id && *existing == ConnectionTeardownKind::FreeConnect
                }) {
                    state.pending.insert(position, (connection_id, kind));
                } else {
                    state.pending.push((connection_id, kind));
                }
            }
            ConnectionTeardownKind::FreeConnect => state.pending.push((connection_id, kind)),
        }
    }

    /// The pending connection teardown orphans, in recorded order.
    pub(crate) fn pending_connection_teardowns(&self) -> Vec<(u64, ConnectionTeardownKind)> {
        lock(&self.teardown_orphans).pending.clone()
    }

    /// Mark a connection id freed by a successful `free_connect`: clear both
    /// orphans for it and supersede any late deferred `disconnect` failure.
    pub(crate) fn mark_connection_freed(&self, connection_id: u64) {
        let mut state = lock(&self.teardown_orphans);
        if state.deferred_disconnects.contains_key(&connection_id) {
            state.freed.insert(connection_id);
        }
        state.pending.retain(|(id, _)| *id != connection_id);
    }

    /// Record that a `disconnect` teardown notice is queued for a later
    /// deferred write, so a concurrent successful `free_connect` still
    /// supersedes its failure.
    pub(crate) fn begin_deferred_disconnect(&self, connection_id: u64) {
        let mut state = lock(&self.teardown_orphans);
        *state.deferred_disconnects.entry(connection_id).or_insert(0) += 1;
    }

    /// Record that one deferred `disconnect` notice resolved. Once none
    /// remains for the connection id, drop its `freed` marker so a long-lived
    /// session does not retain every released connection id.
    pub(crate) fn finish_deferred_disconnect(&self, connection_id: u64) {
        let mut state = lock(&self.teardown_orphans);
        let Some(count) = state.deferred_disconnects.get_mut(&connection_id) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            state.deferred_disconnects.remove(&connection_id);
            state.freed.remove(&connection_id);
        }
    }

    /// The number of freed connection ids still retained for an outstanding
    /// deferred `disconnect` notice, for the pruning unit test.
    #[cfg(test)]
    pub(crate) fn freed_connection_count(&self) -> usize {
        lock(&self.teardown_orphans).freed.len()
    }

    /// Clear only a pending `disconnect` orphan after a successful resend.
    pub(crate) fn clear_connection_disconnect(&self, connection_id: u64) {
        lock(&self.teardown_orphans).pending.retain(|(id, kind)| {
            !(*id == connection_id && *kind == ConnectionTeardownKind::Disconnect)
        });
    }

    /// Drop every connection teardown orphan (a fresh sidecar has no old
    /// server state).
    pub(crate) fn clear_connection_teardowns(&self) {
        let mut state = lock(&self.teardown_orphans);
        state.pending.clear();
        state.freed.clear();
        state.deferred_disconnects.clear();
    }

    pub(crate) fn is_default(&self) -> bool {
        self.is_default
    }

    pub(crate) fn location_key(&self) -> String {
        lock(&self.location_key).clone()
    }

    fn set_location(&self, location_key: &str) {
        *lock(&self.location_key) = location_key.to_owned();
    }

    pub(crate) fn install_info_overrides(&self, overrides: Vec<(SQLUSMALLINT, InfoValue)>) {
        *lock(&self.info_overrides) = overrides;
    }

    pub(crate) fn install_trace_config(&self, config: &DriverConfig) {
        let schema = crate::config::setup_schema_from_config(config.setup_schema.as_deref());
        let trace = crate::trace::TraceConfig::new(
            config.trace_file.clone(),
            config.trace_max_bytes,
            schema,
        );
        *lock(&self.trace_config) = Some(Arc::new(trace));
    }

    pub(crate) fn trace_config(&self) -> Option<Arc<crate::trace::TraceConfig>> {
        lock(&self.trace_config).clone()
    }

    pub(crate) fn info_override(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        lock(&self.info_overrides)
            .iter()
            .find(|(id, _)| *id == info_type)
            .map(|(_, value)| value.clone())
    }

    pub(crate) fn advertised_info(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        lock(&self.advertised_info).get(&info_type).cloned()
    }

    pub(crate) fn install_advertised_info_values(
        &self,
        supports_get_info_advertisement: bool,
        values: &[GetInfoValue],
    ) {
        let map = advertised_info_values(supports_get_info_advertisement, values);
        *lock(&self.advertised_info) = map;
    }

    fn install_advertised_info_from(&self, sidecar: &dyn SidecarClient) {
        self.install_advertised_info_values(
            sidecar.capabilities().supports_get_info_advertisement,
            &sidecar.get_info_values(),
        );
    }

    pub(crate) fn has_sidecar(&self) -> bool {
        self.channel.sidecar().is_some()
    }

    pub(crate) fn sidecar_handle(&self) -> Option<Arc<dyn SidecarClient>> {
        self.channel.sidecar()
    }

    pub(crate) fn record_config_failure(&self, error: &ConfigError) {
        *lock(&self.config_failure) = Some(ConfigFailure {
            sql_state: error.sql_state(),
            message: error.to_string(),
        });
    }

    pub(crate) fn record_config_state(&self, sql_state: &'static str, message: String) {
        *lock(&self.config_failure) = Some(ConfigFailure { sql_state, message });
    }

    pub(crate) fn config_failure(&self) -> Option<ConfigFailure> {
        lock(&self.config_failure).clone()
    }

    pub(crate) fn capabilities(&self) -> SidecarCapabilities {
        self.channel
            .sidecar()
            .map(|sidecar| sidecar.capabilities())
            .unwrap_or_default()
    }

    pub(crate) fn auth_capabilities(&self) -> AuthCapabilities {
        self.channel
            .sidecar()
            .map(|sidecar| sidecar.auth_capabilities())
            .unwrap_or_default()
    }

    pub(crate) fn supports_raw_sql(&self) -> bool {
        self.capabilities().supports_raw_sql
    }

    pub(crate) fn normalizer(&self) -> Arc<Normalizer> {
        Arc::clone(&lock(&self.normalizer))
    }

    pub(crate) fn unimplemented_functions(&self) -> Vec<String> {
        self.capabilities().unimplemented_names()
    }

    fn next_request_id(&self) -> u64 {
        self.next_request_id.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn release_launcher(&self) {
        if self.launcher_released.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(key) = self.channel.launch_key() {
            launcher::release(&key);
        }
    }

    pub(crate) fn shutdown(&self) {
        if let Some(sidecar) = self.channel.stop_and_take() {
            sidecar.shutdown();
        }
    }

    fn install_sidecar(
        &self,
        sidecar: Arc<dyn SidecarClient>,
        plan: GrpcClientPlan,
        next_request_id: u64,
    ) {
        if let Some(launch) = plan.launch.as_ref() {
            let channel: Arc<dyn launcher::LauncherChannel> = self.channel.clone();
            launcher::register_channel(&launch.key, Arc::downgrade(&channel));
        }
        self.install_advertised_info_from(sidecar.as_ref());
        self.clear_connection_teardowns();
        self.channel.install(sidecar, plan);
        self.next_request_id
            .store(next_request_id, Ordering::Relaxed);
    }
}

/// A non-default session could not be established for a connect.
#[derive(Debug)]
pub(crate) enum SessionEstablishError {
    /// The session's configuration was missing (`IM002`) or unusable (`IM001`),
    /// or transport establishment produced a stored state (`08001`/`HY000`).
    Config(ConfigFailure),
    /// A launched process never became ready, or `alloc_env` was rejected.
    Establish(EstablishFailure),
}

pub struct Environment {
    odbc_version: Mutex<SQLINTEGER>,
    odbc_version_set: AtomicBool,
    /// Connections allocated under this environment.
    connections: Mutex<HashMap<usize, Weak<Connection>>>,
    /// The default `flex-odbc` session, created at environment allocation.
    default_session: Arc<Session>,
    /// One session per resolved driver key, including the default once its
    /// location is resolved.
    sessions: Mutex<BTreeMap<String, Arc<Session>>>,
    /// Establishes a sidecar client from a connection plan.
    connector: Arc<dyn SidecarConnector>,
    diags: DiagSink,
    /// Whether a caught panic or recovered lock poison made this handle
    /// unusable (G5-5).
    poisoned: PoisonFlag,
    /// The OAuth2 seams captured when the environment was allocated.
    seams: Seams,
}

/// The result of one connection's turn in the `SQLEndTran` environment fan-out.
enum EndTranOutcome {
    Success,
    Warning(DiagRecord),
    Failure(DiagRecord),
    Timeout(DiagRecord),
    Transport(DiagRecord, Arc<Session>),
}

impl Environment {
    pub(crate) fn new() -> Self {
        Self::build(Arc::new(GrpcSidecarConnector), Seams::capture())
    }

    /// Build an environment that establishes its sidecars through `connector`.
    pub(crate) fn with_connector(connector: Arc<dyn SidecarConnector>) -> Self {
        Self::build(connector, Seams::capture())
    }

    fn build(connector: Arc<dyn SidecarConnector>, seams: Seams) -> Self {
        Self {
            odbc_version: Mutex::new(crate::odbc::SQL_OV_ODBC3),
            odbc_version_set: AtomicBool::new(false),
            connections: Mutex::new(HashMap::new()),
            default_session: Arc::new(Session::create(true)),
            sessions: Mutex::new(BTreeMap::new()),
            connector,
            diags: DiagSink::new(),
            poisoned: PoisonFlag::default(),
            seams,
        }
    }

    /// Mark this environment and every live connection under it unusable after
    /// a caught panic or recovered lock poison.
    pub(crate) fn poison(&self) {
        self.poisoned.poison();
        let connections: Vec<Arc<Connection>> = lock(&self.connections)
            .values()
            .filter_map(|weak| weak.upgrade())
            .collect();
        for connection in connections {
            connection.poison();
        }
    }

    /// Whether this environment was poisoned.
    pub(crate) fn is_poisoned(&self) -> bool {
        self.poisoned.is_poisoned()
    }

    pub(crate) fn default_session(&self) -> Arc<Session> {
        Arc::clone(&self.default_session)
    }

    /// The number of established sessions, including the default.
    #[cfg(test)]
    pub(crate) fn session_count(&self) -> usize {
        lock(&self.sessions).len()
    }

    /// Look up an established non-default session by its resolved location key.
    pub(crate) fn session_by_location(&self, location_key: &str) -> Option<Arc<Session>> {
        lock(&self.sessions).get(location_key).cloned()
    }

    /// Return the session for a resolved driver key, establishing it on first
    /// use. The default key always returns the default session.
    pub(crate) fn session_for_location(
        &self,
        location: &RegistryLocation,
    ) -> Result<Arc<Session>, SessionEstablishError> {
        if location.is_default() {
            return Ok(self.default_session());
        }
        if let Some(session) = self.session_by_location(location.key()) {
            return Ok(session);
        }
        let session = Arc::new(Session::create(false));
        session.set_location(location.key());
        match self.establish_session(&session, location) {
            Ok(EnvReady::Connected) => {
                let mut sessions = lock(&self.sessions);
                if let Some(existing) = sessions.get(location.key()).cloned() {
                    drop(sessions);
                    session.shutdown();
                    Ok(existing)
                } else {
                    sessions.insert(location.key().to_owned(), Arc::clone(&session));
                    Ok(session)
                }
            }
            Ok(EnvReady::HostOnly(failure)) => {
                session.shutdown();
                Err(SessionEstablishError::Config(failure))
            }
            Err(error) => {
                session.shutdown();
                Err(SessionEstablishError::Establish(error))
            }
        }
    }

    /// Whether `SQL_ATTR_ODBC_VERSION` was set on this environment.
    pub(crate) fn odbc_version_set(&self) -> bool {
        self.odbc_version_set.load(Ordering::Relaxed)
    }

    /// The environment's OAuth2 seams.
    pub(crate) fn seams(&self) -> &Seams {
        &self.seams
    }

    /// The environment's ODBC version attribute.
    pub fn odbc_version(&self) -> SQLINTEGER {
        *lock(&self.odbc_version)
    }

    /// Set the environment's ODBC version attribute.
    pub fn set_odbc_version(&self, version: SQLINTEGER) {
        *lock(&self.odbc_version) = version;
        self.odbc_version_set.store(true, Ordering::Relaxed);
    }

    /// Connections allocated under this environment.
    pub(crate) fn connections(&self) -> &Mutex<HashMap<usize, Weak<Connection>>> {
        &self.connections
    }

    /// The environment's diagnostic sink.
    pub fn diags(&self) -> &DiagSink {
        &self.diags
    }

    /// Whether the application selected the ODBC 2.x environment attribute
    /// (`SQL_OV_ODBC2`). The default is `SQL_OV_ODBC3`.
    pub fn is_odbc2(&self) -> bool {
        self.odbc_version() == crate::odbc::SQL_OV_ODBC2
    }

    /// The SQL type a metadata or catalog DATA_TYPE cell reports to the
    /// application under this environment's ODBC version: the ODBC 2.x concise
    /// code (9/10/11) under `SQL_OV_ODBC2`, the ODBC 3.x code (91/92/93)
    /// otherwise. Every other type is returned unchanged.
    pub fn sql_type_for_app(&self, sql_type: SQLSMALLINT) -> SQLSMALLINT {
        if !self.is_odbc2() {
            return sql_type;
        }
        use crate::odbc::convert::types::{SQL_DATE, SQL_TIME, SQL_TIMESTAMP};
        match sql_type {
            crate::odbc::convert::types::SQL_TYPE_DATE => SQL_DATE,
            crate::odbc::convert::types::SQL_TYPE_TIME => SQL_TIME,
            crate::odbc::convert::types::SQL_TYPE_TIMESTAMP => SQL_TIMESTAMP,
            other => other,
        }
    }

    /// The session a connection is bound to, or the default session.
    pub(crate) fn session_for_dbc(&self, dbc: &Connection) -> Arc<Session> {
        dbc.bound_session()
            .unwrap_or_else(|| self.default_session())
    }

    /// Install the per-driver `SQLGetInfo` overrides on the default session.
    #[cfg(test)]
    pub(crate) fn install_info_overrides(&self, overrides: Vec<(SQLUSMALLINT, InfoValue)>) {
        self.default_session.install_info_overrides(overrides);
    }

    /// Install the driver-owned call trace configuration on the default session.
    #[cfg(test)]
    pub(crate) fn install_trace_config(&self, config: &DriverConfig) {
        self.default_session.install_trace_config(config);
    }

    /// The default session's trace configuration, if installed.
    pub(crate) fn trace_config(&self) -> Option<Arc<crate::trace::TraceConfig>> {
        self.default_session.trace_config()
    }

    /// The installed override for `info_type` on the default session.
    pub fn info_override(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        self.default_session.info_override(info_type)
    }

    /// The validated hello advertisement for `info_type` on the default session.
    pub fn advertised_info(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        self.default_session.advertised_info(info_type)
    }

    /// Validate the sidecar's hello advertisement and install it on the default
    /// session.
    #[cfg(test)]
    pub(crate) fn install_advertised_info_values(
        &self,
        supports_get_info_advertisement: bool,
        values: &[GetInfoValue],
    ) {
        self.default_session
            .install_advertised_info_values(supports_get_info_advertisement, values);
    }

    /// Connect the default session's sidecar and run the handshake and
    /// `alloc_env`.
    ///
    /// A configuration discovery failure does not fail the allocation: the
    /// environment is returned host-only with the failure stored for the connect
    /// entrypoints. A configuration that loaded but cannot be used also returns a
    /// host-only environment with a stored `IM001`, including local TLS material
    /// and credential defects. A TLS handshake, trust, or hostname failure is an
    /// establish-time transport failure and stores `08001`. `alloc_env`
    /// rejections are errors with no handle.
    pub(crate) fn establish_sidecar(&self) -> Result<EnvReady, EstablishFailure> {
        let session = self.default_session();
        let result = match RegistryLocation::resolve_production(None) {
            Ok(location) => {
                session.set_location(location.key());
                match DriverConfig::load_by_resolved_location(&location) {
                    Ok(loaded) => {
                        session.install_info_overrides(loaded.config.info_overrides.clone());
                        session.install_trace_config(&loaded.config);
                        let sql_dialect = loaded.config.sql_dialect;
                        match loaded.config.grpc_client_plan(&loaded.base) {
                            Ok(plan) => {
                                let _establishing =
                                    plan.launch.as_ref().map(launcher::establishing);
                                match self.connect_sidecar(&plan) {
                                    Ok(sidecar) => {
                                        self.finish_establish(&session, sidecar, plan, sql_dialect)
                                    }
                                    Err(error) => self.establish_failure(&session, classify(error)),
                                }
                            }
                            Err(error) => Ok(self.host_only_config(&session, &error)),
                        }
                    }
                    Err(error) => Ok(self.host_only_config(&session, &error)),
                }
            }
            Err(error) => Ok(self.host_only_config(&session, &error)),
        };
        let key = session.location_key();
        if !key.is_empty() {
            lock(&self.sessions)
                .entry(key)
                .or_insert_with(|| Arc::clone(&session));
        }
        result
    }

    /// Load one session's driver-key configuration and establish its sidecar.
    fn establish_session(
        &self,
        session: &Arc<Session>,
        location: &RegistryLocation,
    ) -> Result<EnvReady, EstablishFailure> {
        let loaded = match DriverConfig::load_by_resolved_location(location) {
            Ok(loaded) => loaded,
            Err(error) => return Ok(self.host_only_config(session, &error)),
        };
        session.set_location(location.key());
        session.install_info_overrides(loaded.config.info_overrides.clone());
        session.install_trace_config(&loaded.config);
        let sql_dialect = loaded.config.sql_dialect;

        let plan = match loaded.config.grpc_client_plan(&loaded.base) {
            Ok(plan) => plan,
            Err(error) => {
                return Ok(self.host_only_config(session, &error));
            }
        };
        let _establishing = plan.launch.as_ref().map(launcher::establishing);
        let sidecar = match self.connect_sidecar(&plan) {
            Ok(sidecar) => sidecar,
            Err(error) => return self.establish_failure(session, classify(error)),
        };
        self.finish_establish(session, sidecar, plan, sql_dialect)
    }

    /// Establish a sidecar client through the injected connector from a
    /// resolved plan, skipping the driver-config load and the launcher
    /// `establishing` guard.
    #[allow(dead_code)] // test seam.
    pub(crate) fn establish_with_plan(
        &self,
        plan: GrpcClientPlan,
    ) -> Result<EnvReady, EstablishFailure> {
        let session = self.default_session();
        match self.connect_sidecar(&plan) {
            Ok(sidecar) => self.finish_establish(&session, sidecar, plan, SqlDialect::Tsql),
            Err(error) => self.establish_failure(&session, classify(error)),
        }
    }

    /// Map a classified connector failure into a host-only outcome or an error.
    fn establish_failure(
        &self,
        session: &Session,
        outcome: EstablishOutcome,
    ) -> Result<EnvReady, EstablishFailure> {
        match outcome {
            EstablishOutcome::ConfigDefect(error) => Ok(self.host_only_config(session, &error)),
            EstablishOutcome::LaunchFailed(error) => Err(EstablishFailure::Launch(error)),
            EstablishOutcome::Transport(error) => Ok(self.host_only_state(
                session,
                "08001",
                format!("Cannot connect to the sidecar: {error}"),
            )),
        }
    }

    /// Connect a sidecar client for `plan` through the injected connector.
    pub(crate) fn connect_sidecar(
        &self,
        plan: &GrpcClientPlan,
    ) -> Result<Arc<dyn SidecarClient>, SidecarError> {
        self.connector.connect(plan)
    }

    /// Store a configuration failure on a session and return the host-only outcome.
    fn host_only_config(&self, session: &Session, error: &ConfigError) -> EnvReady {
        let failure = ConfigFailure {
            sql_state: error.sql_state(),
            message: error.to_string(),
        };
        *lock(&session.config_failure) = Some(failure.clone());
        EnvReady::HostOnly(failure)
    }

    /// Store a state failure on a session and return the host-only outcome.
    fn host_only_state(
        &self,
        session: &Session,
        sql_state: &'static str,
        message: String,
    ) -> EnvReady {
        let failure = ConfigFailure { sql_state, message };
        *lock(&session.config_failure) = Some(failure.clone());
        EnvReady::HostOnly(failure)
    }

    /// Run the `hello` and `alloc_env` handshake and install the session.
    ///
    /// A non-default session carries the environment's stored ODBC version in
    /// a `set_env_attr` frame after `alloc_env` and before any connect frame.
    fn finish_establish(
        &self,
        session: &Arc<Session>,
        sidecar: Arc<dyn SidecarClient>,
        plan: GrpcClientPlan,
        sql_dialect: SqlDialect,
    ) -> Result<EnvReady, EstablishFailure> {
        match sidecar::run_handshake(
            sidecar.as_ref(),
            0,
            CallDeadline::after(sidecar::env_handshake_deadline()),
        ) {
            Ok(mut next_request_id) => {
                if !session.is_default() && self.odbc_version_set() {
                    let request_id = next_request_id;
                    next_request_id += 1;
                    let version = self.odbc_version();
                    match sidecar.request(
                        request_id,
                        request::Body::SetEnvAttr(SetEnvAttrRequest {
                            attribute: crate::odbc::SQL_ATTR_ODBC_VERSION,
                            value: i64::from(version),
                        }),
                        Some(sidecar::env_handshake_deadline()),
                    ) {
                        Ok(response::Body::Operation(operation))
                            if operation_succeeded(&operation) => {}
                        Ok(response::Body::Operation(operation)) => {
                            sidecar.shutdown();
                            let message = if operation.error_message.is_empty() {
                                "the sidecar rejected set_env_attr".to_owned()
                            } else {
                                operation.error_message
                            };
                            return Ok(self.host_only_state(session, "HY000", message));
                        }
                        Ok(_) => {
                            sidecar.shutdown();
                            return Ok(self.host_only_state(
                                session,
                                "HY000",
                                "unexpected reply to set_env_attr".to_owned(),
                            ));
                        }
                        Err(error) => {
                            sidecar.shutdown();
                            return Ok(self.host_only_state(session, "08001", error.to_string()));
                        }
                    }
                }
                *lock(&session.normalizer) = Arc::new(Normalizer::for_dialect(sql_dialect));
                session.install_sidecar(sidecar, plan, next_request_id);
                Ok(EnvReady::Connected)
            }
            Err(EstablishFailure::Transport(error)) => {
                sidecar.shutdown();
                Ok(self.host_only_state(session, "08001", error.to_string()))
            }
            Err(EstablishFailure::Timeout(message)) => {
                sidecar.shutdown();
                Ok(self.host_only_state(session, "08001", message))
            }
            Err(EstablishFailure::Server(message)) => {
                sidecar.shutdown();
                Ok(self.host_only_state(session, "HY000", message))
            }
            Err(EstablishFailure::Rejected(message)) => {
                sidecar.shutdown();
                Err(EstablishFailure::Rejected(message))
            }
            Err(EstablishFailure::Launch(error)) => {
                sidecar.shutdown();
                Err(EstablishFailure::Launch(error))
            }
        }
    }

    /// Install a freshly established channel on the default session.
    #[allow(dead_code)] // test seam.
    pub(crate) fn install_sidecar(
        &self,
        sidecar: Arc<dyn SidecarClient>,
        plan: GrpcClientPlan,
        next_request_id: u64,
    ) {
        self.default_session
            .install_sidecar(sidecar, plan, next_request_id);
    }

    /// Install the setup engine's transient probe channel and configuration
    /// snapshot under the loaded driver-key location, so the probe's
    /// connection resolves to this same session instead of establishing a
    /// second one for the driver identity.
    pub(crate) fn install_probe_session(
        &self,
        location: &RegistryLocation,
        config: &DriverConfig,
        sidecar: Arc<dyn SidecarClient>,
        plan: GrpcClientPlan,
        next_request_id: u64,
    ) {
        let session = self.default_session();
        session.set_location(location.key());
        session.install_info_overrides(config.info_overrides.clone());
        session.install_trace_config(config);
        *lock(&session.normalizer) = Arc::new(Normalizer::for_dialect(config.sql_dialect));
        session.install_sidecar(sidecar, plan, next_request_id);
        if !location.is_default() {
            lock(&self.sessions).insert(location.key().to_owned(), Arc::clone(&session));
        }
    }

    /// Whether the default session has a channel installed.
    pub fn has_sidecar(&self) -> bool {
        self.default_session.has_sidecar()
    }

    /// The default session's installed sidecar, if any.
    pub(crate) fn sidecar_handle(&self) -> Option<Arc<dyn SidecarClient>> {
        self.default_session.sidecar_handle()
    }

    /// Record a configuration discovery failure on the default session.
    pub fn record_config_failure(&self, error: &ConfigError) {
        self.default_session.record_config_failure(error);
    }

    /// Record a configuration state failure on the default session.
    pub fn record_config_state(&self, sql_state: &'static str, message: String) {
        self.default_session.record_config_state(sql_state, message);
    }

    /// The default session's stored configuration failure, if any.
    pub fn config_failure(&self) -> Option<ConfigFailure> {
        self.default_session.config_failure()
    }

    /// The default session's advertised capabilities.
    pub fn capabilities(&self) -> SidecarCapabilities {
        self.default_session.capabilities()
    }

    /// The default session's auth capabilities.
    pub fn auth_capabilities(&self) -> AuthCapabilities {
        self.default_session.auth_capabilities()
    }

    /// Whether the default session's sidecar opted out of host normalization.
    pub fn supports_raw_sql(&self) -> bool {
        self.default_session.supports_raw_sql()
    }

    /// The default session's normalizer.
    #[cfg(test)]
    pub(crate) fn normalizer(&self) -> Arc<Normalizer> {
        self.default_session.normalizer()
    }

    /// The default session's unimplemented functions.
    pub fn unimplemented_functions(&self) -> Vec<String> {
        self.default_session.unimplemented_functions()
    }

    /// The one absolute instant and report period an operation uses.
    ///
    /// `None` is an ODBC timeout of `0`: the operation waits without a
    /// deadline, as the reference defines.
    fn call_deadline_on(&self, deadline: Option<Duration>) -> CallDeadline {
        match deadline {
            Some(duration) => CallDeadline::after(duration),
            None => CallDeadline::unbounded(),
        }
    }

    fn acquire_on(
        &self,
        session: &Arc<Session>,
        deadline: CallDeadline,
    ) -> Result<Active, IpcError> {
        match session.channel.begin_reopen_until(deadline.at)? {
            Reopen::Acquired(sidecar) => Ok(session.channel.finish_acquired(sidecar)),
            Reopen::Closed => Err(IpcError::Closed),
            Reopen::Plan(plan) => self.reopen(session, &plan, deadline),
        }
    }

    pub(crate) fn ensure_sidecar_on(
        &self,
        session: &Arc<Session>,
        deadline: Option<Duration>,
    ) -> Result<(), IpcError> {
        let deadline = self.call_deadline_on(deadline);
        let _active = self.acquire_on(session, deadline)?;
        Ok(())
    }

    /// Ensure the default channel is open before a caller reads its capability
    /// bits or sends the first frame of an entrypoint.
    pub fn ensure_sidecar(&self, deadline: Option<Duration>) -> Result<(), IpcError> {
        self.ensure_sidecar_on(&self.default_session, deadline)
    }

    fn reopen(
        &self,
        session: &Arc<Session>,
        plan: &GrpcClientPlan,
        deadline: CallDeadline,
    ) -> Result<Active, IpcError> {
        let _establishing = plan.launch.as_ref().map(launcher::establishing);
        // The reopen handshake and connection restore run under the caller's
        // ODBC deadline: `None` (a `0` attribute) waits without a deadline.
        let start = session.next_request_id.load(Ordering::Relaxed);
        let claim = ReopenClaim::claimed(&session.channel);
        let sidecar = match self.connect_sidecar(plan) {
            Ok(sidecar) => sidecar,
            Err(error) => match classify(error) {
                EstablishOutcome::ConfigDefect(error) => {
                    session.record_config_failure(&error);
                    return Err(IpcError::Reestablish(ReestablishError::new(format!(
                        "could not relaunch the sidecar: {error}"
                    ))));
                }
                EstablishOutcome::LaunchFailed(error) => {
                    return Err(IpcError::Reestablish(ReestablishError::new(
                        error.to_string(),
                    )));
                }
                EstablishOutcome::Transport(error) => {
                    let message = error.to_string();
                    return Err(EstablishFailure::Transport(TransportError::with_source(
                        message, error,
                    ))
                    .into_ipc());
                }
            },
        };
        match self.install_reopened_sidecar_on(session, sidecar, start, deadline) {
            Ok(active) => {
                claim.disarm();
                Ok(active)
            }
            Err(error) => Err(error),
        }
    }

    fn install_reopened_sidecar_on(
        &self,
        session: &Arc<Session>,
        sidecar: Arc<dyn SidecarClient>,
        start: u64,
        deadline: CallDeadline,
    ) -> Result<Active, IpcError> {
        let result = sidecar::run_handshake(sidecar.as_ref(), start, deadline).and_then(|next| {
            let next = self.restore_connections_on(session, sidecar.as_ref(), next, deadline)?;
            Ok(next)
        });
        match result {
            Ok((next, restored)) => {
                session.next_request_id.store(next, Ordering::Relaxed);
                let supports = sidecar.capabilities().supports_get_info_advertisement;
                let values = sidecar.get_info_values();
                match session.channel.finish_reopen(sidecar) {
                    Some(active) => {
                        session.install_advertised_info_values(supports, &values);
                        session.clear_connection_teardowns();
                        self.free_orphaned_restored_connections(session, &restored);
                        Ok(active)
                    }
                    None => Err(IpcError::Closed),
                }
            }
            Err(error) => {
                sidecar.shutdown();
                Err(error.into_ipc())
            }
        }
    }

    /// Re-create the server-side connection for every allocated DBC bound to a
    /// reopened session and update its assigned id.
    pub(crate) fn restore_connections_on(
        &self,
        session: &Arc<Session>,
        sidecar: &dyn SidecarClient,
        mut next_request_id: u64,
        deadline: CallDeadline,
    ) -> Result<(u64, Vec<(usize, u64)>), EstablishFailure> {
        let mut restored = Vec::new();
        let children: Vec<(usize, Weak<Connection>)> = lock(&self.connections)
            .iter()
            .map(|(id, weak)| (*id, weak.clone()))
            .collect();
        for (id, weak) in children {
            let Some(dbc) = weak.upgrade() else {
                continue;
            };
            // Close the upgrade/free race: a concurrent free removed the
            // token from the registry before dropping its strong reference.
            if !super::registry::is_live(id) {
                continue;
            }
            // A connection id of 0 has no server-side connection to restore.
            if dbc.connection_id().get() == 0 {
                continue;
            }
            let bound_here = match dbc.bound_session() {
                Some(bound) => Arc::ptr_eq(&bound, session),
                None => session.is_default(),
            };
            if !bound_here {
                continue;
            }
            let request_id = next_request_id;
            next_request_id += 1;
            match sidecar.request_until(
                request_id,
                request::Body::AllocConnect(AllocConnectRequest {}),
                deadline,
            ) {
                Ok(response::Body::Operation(operation))
                    if operation.connection_id != 0 && operation_succeeded(&operation) =>
                {
                    // Close the alloc/free race: a concurrent
                    // `SQLFreeHandle(DBC)` can remove the token and run
                    // `release` while `AllocConnect` is in flight. The channel
                    // is not yet installed with the new sidecar, so that
                    // release sends no `free_connect`; free the orphaned
                    // server connection on the new sidecar instead and leave
                    // the new id off the freed DBC. Cleanup is best-effort and
                    // never fails the restore.
                    if !super::registry::is_live(id) {
                        let request_id = next_request_id;
                        next_request_id += 1;
                        drop(sidecar.request_until(
                            request_id,
                            request::Body::FreeConnect(FreeConnectRequest {
                                connection_id: operation.connection_id,
                            }),
                            deadline,
                        ));
                        continue;
                    }
                    dbc.set_connection_id(WireConnId::from(operation.connection_id));
                    dbc.clear_pending_statement_frees();
                    // A transparent reopen re-allocates the connection
                    // autocommit-ON with no transaction (ADR 0036).
                    dbc.attributes().reset_autocommit();
                    // A reopened session is a new server-side connection; the
                    // per-connection cached values (DBMS name/version,
                    // SQL_TXN_CAPABLE, SQL_USER_NAME) must be re-read.
                    dbc.clear_dbms_cache();
                    restored.push((id, operation.connection_id));
                }
                Ok(_) => {
                    return Err(EstablishFailure::Transport(TransportError::new(
                        "the sidecar could not restore a connection on reopen",
                    )));
                }
                Err(error) => {
                    return Err(EstablishFailure::from_ipc(
                        "connection restore failed",
                        error,
                    ));
                }
            }
        }
        Ok((next_request_id, restored))
    }

    /// Free server connections restored for DBCs that were freed before the
    /// reopened sidecar was installed.
    ///
    /// A `SQLFreeHandle(DBC)` racing the reopen runs `Connection::release`
    /// while the channel is still closed or reopening, so its `free_connect`
    /// notice sees no session and sends nothing. Once `finish_reopen` makes
    /// the channel open again, the restored id can be freed on it. A free
    /// after the reopen already sent its own `free_connect`; a duplicate is
    /// idempotent. Cleanup is best-effort and never fails the reopen.
    fn free_orphaned_restored_connections(
        &self,
        session: &Arc<Session>,
        restored: &[(usize, u64)],
    ) {
        for &(id, connection_id) in restored {
            if super::registry::is_live(id) {
                continue;
            }
            let _ = self.notify_on(
                session,
                "free_connect",
                connection_id,
                |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
                Some(super::TEARDOWN_TIMEOUT),
            );
        }
    }

    /// Send one request to a session's sidecar under `deadline`.
    pub(crate) fn request_on(
        &self,
        session: &Arc<Session>,
        mut body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline_on(deadline);
        let queued = request_target(&body).map(|target| session.enqueue_queued(target));
        let active = match self.acquire_on(session, deadline) {
            Ok(active) => active,
            Err(error) => {
                zeroize_body(&mut body);
                return Err(error);
            }
        };
        self.flush_teardown_orphans(session, None);
        let request_id = session.next_request_id();
        active
            .sidecar
            .request_until_queued(request_id, body, deadline, queued)
    }

    /// Send one request to the default session's sidecar under `deadline`.
    pub fn request(
        &self,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        self.request_on(&self.default_session, body, deadline)
    }

    /// Send one request whose body embeds a connection id.
    pub fn request_with_connection(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        self.request_with_connection_then(dbc, build, deadline, |_| {})
    }

    /// Send one request whose body embeds a connection id, then run `then` on
    /// its reply while the request slot is still held.
    pub fn request_with_connection_then(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        then: impl FnOnce(&response::Body),
    ) -> Result<response::Body, IpcError> {
        let session = self.session_for_dbc(dbc);
        self.request_with_connection_then_on(&session, dbc, build, deadline, then)
    }

    pub(crate) fn request_with_connection_then_on(
        &self,
        session: &Arc<Session>,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        then: impl FnOnce(&response::Body),
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline_on(deadline);
        let mut body = build(dbc.connection_id().get());
        let queued = request_target(&body).map(|target| session.enqueue_queued(target));
        let active = match self.acquire_on(session, deadline) {
            Ok(active) => active,
            Err(error) => {
                zeroize_body(&mut body);
                return Err(error);
            }
        };
        self.flush_teardown_orphans(session, Some(dbc));
        let request_id = session.next_request_id();
        let reply = active
            .sidecar
            .request_until_queued(request_id, body, deadline, queued);
        if let Ok(reply) = &reply {
            then(reply);
        }
        reply
    }

    /// Record a failed notification-only teardown on the surviving environment
    /// handle.
    pub fn record_teardown_failure(&self, frame: &str, outcome: &NotifyOutcome) {
        if let NotifyOutcome::Failed(error) = outcome {
            record_teardown_error(&self.diags, frame, error);
        }
    }

    /// Send a teardown notification on `session` for `connection_id`.
    pub(crate) fn notify_on(
        &self,
        session: &Arc<Session>,
        frame: &'static str,
        connection_id: u64,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> NotifyOutcome {
        self.notify_on_impl(session, frame, connection_id, build, deadline, None)
    }

    /// Send a teardown notification on `session` that updates an orphan on its
    /// owner when a deferred write resolves (`Some(error)` on failure, `None`
    /// on success).
    pub(crate) fn notify_on_with_orphan(
        &self,
        session: &Arc<Session>,
        frame: &'static str,
        connection_id: u64,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        orphan: DeferredOrphanRecorder,
    ) -> NotifyOutcome {
        self.notify_on_impl(session, frame, connection_id, build, deadline, Some(orphan))
    }

    fn notify_on_impl(
        &self,
        session: &Arc<Session>,
        frame: &'static str,
        connection_id: u64,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        orphan: Option<DeferredOrphanRecorder>,
    ) -> NotifyOutcome {
        let deadline = self.call_deadline_on(deadline);
        let sidecar = match session.channel.reserve_notice() {
            Reservation::Acquired(sidecar) => sidecar,
            Reservation::NoSession => return NotifyOutcome::Sent,
            Reservation::Dead => return NotifyOutcome::Failed(IpcError::Closed),
        };
        let active = session.channel.finish_acquired(sidecar);
        let body = build(connection_id);
        let request_id = session.next_request_id();
        let diags = self.diags.clone();
        // Track an outstanding deferred disconnect before the notice can be
        // flushed by another thread, so a concurrent `free_connect` still sees
        // it and supersedes its late failure.
        let tracks_deferred_disconnect = frame == "disconnect";
        if tracks_deferred_disconnect {
            session.begin_deferred_disconnect(connection_id);
        }
        let recorder_session = Arc::clone(session);
        let report: TeardownFailureReporter =
            Box::new(move |frame: &str, error: Option<&IpcError>| {
                if let Some(error) = error {
                    record_teardown_diagnostic(&diags, frame, error);
                }
                if let Some(orphan) = &orphan {
                    orphan(frame, error);
                }
                if tracks_deferred_disconnect {
                    recorder_session.finish_deferred_disconnect(connection_id);
                }
            });
        let outcome = active
            .sidecar
            .notify(request_id, body, deadline.at, frame, report);
        if tracks_deferred_disconnect && outcome != NotifyOutcome::Deferred {
            session.finish_deferred_disconnect(connection_id);
        }
        outcome
    }

    /// Send a teardown notification on the DBC's bound session.
    pub fn notify(
        &self,
        frame: &'static str,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> NotifyOutcome {
        let session = self.session_for_dbc(dbc);
        self.notify_on(&session, frame, dbc.connection_id().get(), build, deadline)
    }

    /// Send a teardown notification on the DBC's bound session that updates an
    /// orphan on its owner when a deferred write resolves.
    pub fn notify_with_orphan(
        &self,
        frame: &'static str,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        orphan: DeferredOrphanRecorder,
    ) -> NotifyOutcome {
        let session = self.session_for_dbc(dbc);
        self.notify_on_with_orphan(
            &session,
            frame,
            dbc.connection_id().get(),
            build,
            deadline,
            orphan,
        )
    }

    /// Resend pending teardown orphans before a forwarded request frame.
    ///
    /// Connection teardown orphans are session-scoped; statement-free orphans
    /// belong to `statement_owner` and are resent only before that connection's
    /// own request. Each resend is notification-only under the fixed teardown
    /// deadline and never fails the application request.
    fn flush_teardown_orphans(&self, session: &Arc<Session>, statement_owner: Option<&Connection>) {
        let deadline = Some(super::TEARDOWN_TIMEOUT);
        for (connection_id, kind) in session.pending_connection_teardowns() {
            let frame = match kind {
                ConnectionTeardownKind::Disconnect => "disconnect",
                ConnectionTeardownKind::FreeConnect => "free_connect",
            };
            let recorder_session = Arc::clone(session);
            let orphan: DeferredOrphanRecorder = match kind {
                ConnectionTeardownKind::Disconnect => Box::new(move |_frame, error| {
                    if error.is_none() {
                        recorder_session.clear_connection_disconnect(connection_id);
                    }
                }),
                ConnectionTeardownKind::FreeConnect => Box::new(move |_frame, error| {
                    if error.is_none() {
                        recorder_session.mark_connection_freed(connection_id);
                    }
                }),
            };
            let outcome = match kind {
                ConnectionTeardownKind::Disconnect => self.notify_on_with_orphan(
                    session,
                    frame,
                    connection_id,
                    |connection_id| request::Body::Disconnect(DisconnectRequest { connection_id }),
                    deadline,
                    orphan,
                ),
                ConnectionTeardownKind::FreeConnect => self.notify_on_with_orphan(
                    session,
                    frame,
                    connection_id,
                    |connection_id| {
                        request::Body::FreeConnect(FreeConnectRequest { connection_id })
                    },
                    deadline,
                    orphan,
                ),
            };
            if matches!(outcome, NotifyOutcome::Sent) {
                match kind {
                    ConnectionTeardownKind::Disconnect => {
                        session.clear_connection_disconnect(connection_id);
                    }
                    ConnectionTeardownKind::FreeConnect => {
                        session.mark_connection_freed(connection_id);
                    }
                }
            }
            self.record_teardown_failure(frame, &outcome);
        }
        let Some(dbc) = statement_owner else {
            return;
        };
        let connection_id = dbc.connection_id().get();
        if connection_id == 0 {
            return;
        }
        for statement_id in dbc.pending_statement_frees() {
            let pending = dbc.pending_statement_free_handle();
            let orphan: DeferredOrphanRecorder = Box::new(move |_frame, error| {
                if error.is_none() {
                    lock(&pending).retain(|id| *id != statement_id);
                }
            });
            let outcome = self.notify_on_with_orphan(
                session,
                "free_stmt",
                connection_id,
                |connection_id| {
                    request::Body::FreeStmt(FreeStmtRequest {
                        connection_id,
                        statement_id,
                    })
                },
                deadline,
                orphan,
            );
            if matches!(outcome, NotifyOutcome::Sent) {
                dbc.clear_pending_statement_free(statement_id);
            }
            self.record_teardown_failure("free_stmt", &outcome);
        }
    }

    /// Send one data request on the DBC's bound session, refreshing once on a
    /// `28000` when both sides support it.
    pub fn request_with_refresh(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let session = self.session_for_dbc(dbc);
        self.request_with_refresh_on(&session, dbc, build, deadline)
    }

    pub(crate) fn request_with_refresh_on(
        &self,
        session: &Arc<Session>,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline_on(deadline);
        let connection_id = dbc.connection_id().get();
        let mut body = build(connection_id);
        let mut queued = request_target(&body).map(|target| session.enqueue_queued(target));
        let active = match self.acquire_on(session, deadline) {
            Ok(active) => active,
            Err(error) => {
                zeroize_body(&mut body);
                return Err(error);
            }
        };
        self.flush_teardown_orphans(session, Some(dbc));
        let refresh = dbc.refresh_context();
        let sidecar = &active.sidecar;
        let send = |body: request::Body, internal: bool| {
            let request_id = session.next_request_id();
            if internal {
                sidecar.request_internal(request_id, body, deadline, connection_id)
            } else {
                sidecar.request_until_queued(request_id, body, deadline, queued.take())
            }
        };
        let (result, _cloned) = crate::odbc::auth::RetryPolicy::run(
            connection_id,
            refresh.as_deref(),
            sidecar.capabilities().supports_auth_refresh,
            body,
            send,
            || sidecar.shutdown(),
        );
        result
    }

    /// Send a cancel frame on `session` for the in-flight request `build` names.
    pub(crate) fn cancel_on(
        &self,
        session: &Arc<Session>,
        build: impl FnOnce() -> CancelTarget,
    ) -> CancelOutcome {
        let target = build();
        // Trip a request registered before an idle-closed channel reopened even
        // when no channel can carry a cancel frame.
        session.cancel_queued(target);
        let Some(sidecar) = session.channel.reserve() else {
            return CancelOutcome::NoOperation;
        };
        let active = session.channel.finish_acquired(sidecar);
        let request_id = session.next_request_id();
        active.sidecar.cancel(request_id, target)
    }

    /// Send a cancel frame on the default session.
    pub fn cancel(&self, build: impl FnOnce() -> CancelTarget) -> CancelOutcome {
        self.cancel_on(&self.default_session, build)
    }

    pub(crate) fn connection_connected_on(&self, session: &Arc<Session>) {
        session.channel.connection_connected();
    }

    /// Record that a connection opened on the default session.
    pub fn connection_connected(&self) {
        self.connection_connected_on(&self.default_session);
    }

    pub(crate) fn connection_disconnected_on(&self, session: &Arc<Session>) {
        session.channel.connection_disconnected();
    }

    /// Record that a connection is no longer open on the default session.
    pub fn connection_disconnected(&self) {
        self.connection_disconnected_on(&self.default_session);
    }

    pub(crate) fn shutdown_on(&self, session: &Arc<Session>) {
        if let Some(sidecar) = session.channel.stop_and_take() {
            sidecar.shutdown();
        }
    }

    /// Terminate the default channel, if present. Idempotent.
    pub fn shutdown(&self) {
        self.shutdown_on(&self.default_session);
    }

    fn all_sessions(&self) -> Vec<Arc<Session>> {
        let mut sessions = vec![Arc::clone(&self.default_session)];
        for session in lock(&self.sessions).values() {
            if !Arc::ptr_eq(session, &self.default_session) {
                sessions.push(Arc::clone(session));
            }
        }
        sessions
    }

    /// `SQLFreeHandle(ENV)`: release every session's launcher entry, stop its
    /// idle thread, send `free_env` to each open channel under that session's
    /// own handshake deadline, and close it.
    pub fn dissolve(&self, _deadline: Duration) {
        for session in self.all_sessions() {
            session.release_launcher();
            let Some(sidecar) = session.channel.stop_and_take() else {
                continue;
            };
            let request_id = session.next_request_id();
            drop(sidecar.request(
                request_id,
                request::Body::FreeEnv(FreeEnvRequest {}),
                Some(sidecar::env_handshake_deadline()),
            ));
            sidecar.shutdown();
        }
    }

    /// Release every session's launcher entry once, on free or drop.
    fn release_launcher(&self) {
        for session in self.all_sessions() {
            session.release_launcher();
        }
    }

    /// `SQLEndTran` for an environment scope.
    ///
    /// An invalid completion type is `HY012` on this environment. Otherwise
    /// the live DBCs are snapshotted in ascending handle-id order and each
    /// eligible connection (connected, transaction-capable, autocommit mirror
    /// `Off` or `Unknown`) receives one `end_tran` request sequentially on its
    /// own connection-scoped path (ADR 0036). With no eligible connection the
    /// call is the shipped local no-op success.
    pub fn end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        if completion_type != SQL_COMMIT && completion_type != SQL_ROLLBACK {
            self.diags.set(
                SqlState::InvalidTransactionOperationCode,
                0,
                format!("Invalid transaction operation code {completion_type}"),
            );
            return SQL_ERROR;
        }
        let operation = if completion_type == SQL_COMMIT {
            EndTranOperation::Commit
        } else {
            EndTranOperation::Rollback
        };
        let mut handles: Vec<(usize, Weak<Connection>)> = lock(&self.connections)
            .iter()
            .map(|(id, weak)| (*id, weak.clone()))
            .collect();
        handles.sort_by_key(|(id, _)| *id);

        let mut first_failure: Option<DiagRecord> = None;
        let mut first_warning: Option<DiagRecord> = None;
        let mut failed_sessions: Vec<Arc<Session>> = Vec::new();

        for (id, weak) in handles {
            let Some(dbc) = weak.upgrade() else {
                continue;
            };
            if !super::is_live(id) || !dbc.is_connected() {
                continue;
            }
            if dbc.attributes().autocommit() == AutocommitMirror::On {
                continue;
            }
            let session = self.session_for_dbc(&dbc);
            // Check the failed-session set before resolving `SQL_TXN_CAPABLE`:
            // a transport failure shut the session's channel down, so the
            // query would fail again, but later DBCs bound to it still receive
            // the 08007 record without a request.
            if failed_sessions
                .iter()
                .any(|failed| Arc::ptr_eq(failed, &session))
            {
                dbc.diags().set(
                    SqlState::ConnectionFailureDuringTransaction,
                    0,
                    sidecar_communication_message(" during end_tran", "the session failed"),
                );
                if first_failure.is_none() {
                    first_failure = dbc.diags().records().into_iter().next();
                }
                continue;
            }
            match self.end_tran_capability(&dbc, &session) {
                Ok(true) => {}
                Ok(false) => continue,
                Err((failed_session, record)) => {
                    if first_failure.is_none() {
                        first_failure = Some(record);
                    }
                    if let Some(failed) = failed_session {
                        failed_sessions.push(failed);
                    }
                    continue;
                }
            }
            if dbc.has_pending_need_data() {
                dbc.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: a statement is in SQL_NEED_DATA",
                );
                if first_failure.is_none() {
                    first_failure = dbc.diags().records().into_iter().next();
                }
                continue;
            }
            match self.end_tran_one(&dbc, operation, &session) {
                EndTranOutcome::Success => {}
                EndTranOutcome::Warning(record) => {
                    if first_warning.is_none() {
                        first_warning = Some(record);
                    }
                }
                EndTranOutcome::Failure(record) => {
                    if first_failure.is_none() {
                        first_failure = Some(record);
                    }
                }
                EndTranOutcome::Timeout(record) => {
                    if first_failure.is_none() {
                        first_failure = Some(record);
                    }
                    break;
                }
                EndTranOutcome::Transport(record, failed) => {
                    if first_failure.is_none() {
                        first_failure = Some(record);
                    }
                    failed_sessions.push(failed);
                }
            }
        }

        if let Some(failure) = first_failure {
            self.diags.set_records(vec![failure], SQL_ERROR);
            SQL_ERROR
        } else if let Some(warning) = first_warning {
            self.diags.set_records(vec![warning], SQL_SUCCESS_WITH_INFO);
            SQL_SUCCESS_WITH_INFO
        } else {
            self.diags.clear();
            SQL_SUCCESS
        }
    }

    /// Resolve the sidecar's `SQL_TXN_CAPABLE` for one ENV fan-out connection.
    /// Returns `Ok(true)` to forward `end_tran`, `Ok(false)` for
    /// `SQL_TC_NONE`, or the diagnostic plus a session that failed in
    /// transport.
    fn end_tran_capability(
        &self,
        dbc: &Arc<Connection>,
        session: &Arc<Session>,
    ) -> Result<bool, (Option<Arc<Session>>, DiagRecord)> {
        match txn_capable_value(dbc) {
            Ok(SQL_TC_NONE) => Ok(false),
            Ok(_) => Ok(true),
            Err(InfoError::Transport(error)) => {
                let timeout = matches!(error, IpcError::Timeout { .. });
                let cancelled = matches!(error, IpcError::Cancelled);
                let transport = !timeout && !cancelled && !error.is_request_failure();
                finish_dbc(
                    dbc.diags(),
                    self,
                    dbc,
                    Err(request_failure(
                        error,
                        SqlState::ConnectionTimeoutExpired,
                        SqlState::ConnectionFailureDuringTransaction,
                        " during end_tran",
                    )),
                );
                let record = first_end_tran_record(dbc);
                let failed = transport.then(|| Arc::clone(session));
                Err((failed, record))
            }
            Err(error) => {
                post_info_error(dbc, error);
                Err((None, first_end_tran_record(dbc)))
            }
        }
    }

    /// Send one connection's `end_tran` request and classify the outcome for
    /// the environment fan-out.
    fn end_tran_one(
        &self,
        dbc: &Arc<Connection>,
        operation: EndTranOperation,
        session: &Arc<Session>,
    ) -> EndTranOutcome {
        let deadline = dbc.attributes().connection_timeout();
        let reply = self.request_with_refresh_on(
            session,
            dbc,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: operation as i32,
                })
            },
            deadline,
        );
        match reply {
            Ok(response::Body::Operation(reply)) => match map_end_tran_reply(dbc.diags(), &reply) {
                SQL_SUCCESS => EndTranOutcome::Success,
                SQL_SUCCESS_WITH_INFO => EndTranOutcome::Warning(first_end_tran_record(dbc)),
                _ => EndTranOutcome::Failure(first_end_tran_record(dbc)),
            },
            Ok(_) => {
                dbc.diags()
                    .unexpected_reply(SqlState::GeneralError, "end_tran");
                EndTranOutcome::Failure(first_end_tran_record(dbc))
            }
            Err(error) => {
                let timeout = matches!(error, IpcError::Timeout { .. });
                let cancelled = matches!(error, IpcError::Cancelled);
                let transport = !timeout && !cancelled && !error.is_request_failure();
                finish_dbc(
                    dbc.diags(),
                    self,
                    dbc,
                    Err(request_failure(
                        error,
                        SqlState::ConnectionTimeoutExpired,
                        SqlState::ConnectionFailureDuringTransaction,
                        " during end_tran",
                    )),
                );
                let record = first_end_tran_record(dbc);
                if timeout {
                    EndTranOutcome::Timeout(record)
                } else if transport {
                    EndTranOutcome::Transport(record, Arc::clone(session))
                } else {
                    EndTranOutcome::Failure(record)
                }
            }
        }
    }
}

fn first_end_tran_record(dbc: &Connection) -> DiagRecord {
    dbc.diags()
        .records()
        .into_iter()
        .next()
        .unwrap_or_else(|| DiagRecord::new(SqlState::GeneralError, 0, "end_tran failed"))
}

impl Drop for Environment {
    /// A dropped environment joins its idle timer and closes an open channel,
    /// even when `SQLFreeHandle(ENV)` was never reached (a host-only or failed
    /// allocation has no timer and nothing to close). The launcher entry is
    /// released so the child's idle rule starts even without an explicit free.
    fn drop(&mut self) {
        self.release_launcher();
        for session in self.all_sessions() {
            self.shutdown_on(&session);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use flex_odbc_proto::{
        EndTranOperation, HelloResponse, OperationResponse, OperationStatus, Request, Response,
        get_info_value,
    };

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::odbc::convert::types::{
        SQL_BIT, SQL_DATE, SQL_DOUBLE, SQL_INTEGER, SQL_TIME, SQL_TIMESTAMP, SQL_TYPE_DATE,
        SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_WVARCHAR,
    };
    use crate::odbc::handles;
    use crate::odbc::{
        SQL_GROUP_BY, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
        SQL_INVALID_HANDLE, SQL_NTS, SQL_NULL_HANDLE, SQLHANDLE, SQLPOINTER,
    };
    use crate::platform;
    use crate::sidecar::Sidecar;
    use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};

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
            pin: None,
            launch: None,
        }
    }

    fn advertised_number(info_type: SQLUSMALLINT, number: u64) -> GetInfoValue {
        GetInfoValue {
            info_type: u32::from(info_type),
            value: Some(get_info_value::Value::Number(number)),
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum HandshakeOutcome {
        Success,
        HelloTransportError,
        RestoreConnectFailure,
    }

    fn response(request_id: u64, body: response::Body) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    fn operation(success: bool) -> response::Body {
        response::Body::Operation(OperationResponse {
            success,
            ..Default::default()
        })
    }

    fn spawn_handshake_responder(
        sidecar: Arc<Sidecar>,
        requests: Receiver<Request>,
        values: Vec<GetInfoValue>,
        outcome: HandshakeOutcome,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            if outcome == HandshakeOutcome::HelloTransportError {
                sidecar.dispatch_for_test(response(hello.request_id, operation(true)));
                return;
            }
            sidecar.dispatch_for_test(response(
                hello.request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    supports_get_info_advertisement: true,
                    get_info_values: values,
                    ..Default::default()
                }),
            ));
            let alloc_env = requests.recv().expect("alloc_env reaches the writer");
            sidecar.dispatch_for_test(response(alloc_env.request_id, operation(true)));
            if outcome == HandshakeOutcome::RestoreConnectFailure {
                let alloc_connect = requests.recv().expect("alloc_connect reaches the writer");
                sidecar.dispatch_for_test(response(alloc_connect.request_id, operation(false)));
            }
        })
    }

    fn test_sidecar() -> (Arc<Sidecar>, Receiver<Request>) {
        let (sidecar, requests) = Sidecar::test_stub();
        (Arc::new(sidecar), requests)
    }

    #[test]
    fn bookmarks_require_the_static_cursor_capability() {
        // A sidecar that advertises bookmarks without a static snapshot must
        // not accept SQL_UB_VARIABLE, because SQLGetInfo reports no bookmark
        // bits without static support (ADR 0010 decision 12).
        let bookmarks = |static_cursor, bookmarks| {
            SidecarCapabilities {
                supports_static_cursor: static_cursor,
                supports_bookmarks: bookmarks,
                ..Default::default()
            }
            .bookmarks()
        };
        assert!(!bookmarks(false, true));
        assert!(!bookmarks(false, false));
        assert!(!bookmarks(true, false));
        assert!(bookmarks(true, true));
    }

    #[test]
    fn a_host_only_environment_supports_no_bookmarks() {
        let env = Environment::new();
        assert!(!env.capabilities().bookmarks());
    }

    #[test]
    fn a_host_only_or_idle_closed_environment_does_not_support_raw_sql() {
        let env = Environment::new();
        assert!(
            !env.supports_raw_sql(),
            "a host-only environment reports the default false"
        );

        env.default_session.channel.mark_idle_closed();
        assert!(
            !env.supports_raw_sql(),
            "an idle-closed environment reports the default false"
        );
    }

    #[test]
    fn the_app_sql_type_follows_the_odbc_version() {
        let env = Environment::new();
        // The default is SQL_OV_ODBC3: the 3.x datetime codes are unchanged.
        for sql_type in [
            SQL_TYPE_DATE,
            SQL_TYPE_TIME,
            SQL_TYPE_TIMESTAMP,
            SQL_INTEGER,
        ] {
            assert_eq!(env.sql_type_for_app(sql_type), sql_type);
        }

        env.set_odbc_version(crate::odbc::SQL_OV_ODBC2);
        assert_eq!(env.sql_type_for_app(SQL_TYPE_DATE), SQL_DATE);
        assert_eq!(env.sql_type_for_app(SQL_TYPE_TIME), SQL_TIME);
        assert_eq!(env.sql_type_for_app(SQL_TYPE_TIMESTAMP), SQL_TIMESTAMP);
        // Non-datetime types are version-independent.
        for sql_type in [SQL_INTEGER, SQL_DOUBLE, SQL_WVARCHAR, SQL_BIT] {
            assert_eq!(env.sql_type_for_app(sql_type), sql_type);
        }
    }

    #[test]
    fn a_teardown_notice_with_no_live_channel_records_no_failure() {
        // A host-only or idle-closed environment has no session to notify, so
        // freeing a connection or statement is a clean no-op, not a leak that
        // posts 08S01 on the surviving environment handle.
        let env = Environment::new();
        let dbc = Connection::new(
            Arc::new(Environment::new()),
            crate::odbc::handles::DbcId::from(1),
            WireConnId::new(0),
        );
        let outcome = env.notify(
            "free_connect",
            &dbc,
            |_| unreachable!("a channel-less environment invokes no body"),
            Some(Duration::from_secs(1)),
        );

        assert_eq!(outcome, NotifyOutcome::Sent);
        env.record_teardown_failure("free_connect", &outcome);
        assert!(
            env.diags.is_empty(),
            "an ordinary free with no live channel records no diagnostic"
        );
    }

    #[test]
    fn a_teardown_notice_on_a_dead_channel_records_the_failure() {
        // A transport failure or shutdown terminated the channel, so the
        // server-side object may still exist: the notice reports the failure
        // instead of pretending the free was clean.
        let env = Environment::new();
        assert!(
            env.default_session.channel.stop_and_take().is_none(),
            "a host-only channel has no sidecar to take"
        );
        let dbc = Connection::new(
            Arc::new(Environment::new()),
            crate::odbc::handles::DbcId::from(1),
            WireConnId::new(0),
        );
        let outcome = env.notify(
            "free_connect",
            &dbc,
            |_| unreachable!("a dead channel invokes no body"),
            Some(Duration::from_secs(1)),
        );

        assert_eq!(outcome, NotifyOutcome::Failed(IpcError::Closed));
        env.record_teardown_failure("free_connect", &outcome);
        let records = env.diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "08S01");
    }

    #[test]
    fn install_sidecar_installs_the_advertised_map_and_keeps_it_on_idle_close() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let (sidecar, _requests) = test_sidecar();
        sidecar.install_capabilities(SidecarCapabilities {
            supports_get_info_advertisement: true,
            ..Default::default()
        });
        sidecar.install_get_info_values(vec![advertised_number(SQL_GROUP_BY, 1)]);
        env.install_sidecar(sidecar, plan(), 0);

        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(
            crate::odbc::info::get_info(&dbc, SQL_GROUP_BY).unwrap(),
            InfoValue::SmallInt(1),
            "a never-connected DBC answers the advertised value"
        );

        env.default_session.channel.mark_idle_closed();
        assert_eq!(
            crate::odbc::info::get_info(&dbc, SQL_GROUP_BY).unwrap(),
            InfoValue::SmallInt(1),
            "an idle close keeps the environment-scoped advertisement"
        );
        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn install_sidecar_ignores_the_list_when_the_response_bit_is_false() {
        let env = Environment::new();
        let (sidecar, _requests) = test_sidecar();
        sidecar.install_capabilities(SidecarCapabilities {
            supports_get_info_advertisement: false,
            ..Default::default()
        });
        sidecar.install_get_info_values(vec![advertised_number(SQL_GROUP_BY, 1)]);
        env.install_sidecar(sidecar, plan(), 0);

        assert_eq!(env.advertised_info(SQL_GROUP_BY), None);
        env.default_session.channel.mark_idle_closed();
    }

    #[test]
    fn reopen_replaces_the_advertised_map() {
        let env = Environment::new();
        env.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 1)]);
        env.default_session.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::Success,
        );
        let result = env.install_reopened_sidecar_on(
            &env.default_session,
            sidecar,
            0,
            CallDeadline::after(Duration::from_millis(100)),
        );
        assert!(result.is_ok(), "the reopen installs the new channel");
        drop(result);
        responder.join().expect("responder");

        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(2))
        );
        env.default_session.channel.mark_idle_closed();
    }

    #[test]
    fn reopen_handshake_reports_the_callers_budget() {
        let env = Environment::new();
        env.default_session.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            std::thread::sleep(Duration::from_millis(200));
            responder_sidecar.dispatch_for_test(response(hello.request_id, operation(true)));
        });
        let result = env.install_reopened_sidecar_on(
            &env.default_session,
            sidecar,
            0,
            CallDeadline::after(Duration::from_millis(100)),
        );
        match result {
            Ok(_) => panic!("the handshake must miss the caller's 100 ms deadline"),
            Err(IpcError::Reestablish(error)) => assert!(
                error.to_string().contains("within 100 ms"),
                "the reopen reports the caller's budget, not the time left: {error}"
            ),
            Err(other) => panic!("expected a reestablish timeout, got {other:?}"),
        }
        responder.join().expect("responder");
    }

    #[test]
    fn reopen_with_no_deadline_waits_past_the_handshake_constant() {
        let (first, first_requests) = Sidecar::test_stub();
        let first = Arc::new(first);
        let (second, second_requests) = Sidecar::test_stub();
        let second = Arc::new(second);
        let connector = Arc::new(BlockingReopenConnector {
            first: Mutex::new(Some(Arc::clone(&first))),
            second: Mutex::new(Some(Arc::clone(&second))),
            started: Mutex::new(None),
            release: Mutex::new(None),
        });
        let env = Arc::new(Environment::with_connector(connector));
        let first_responder = spawn_handshake_responder(
            Arc::clone(&first),
            first_requests,
            Vec::new(),
            HandshakeOutcome::Success,
        );
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        first_responder.join().expect("first handshake responder");

        let session = env.default_session();
        session.channel.mark_idle_closed();

        let second_sidecar = Arc::clone(&second);
        let second_responder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            answer_handshake_and_return_requests(&second_sidecar, second_requests)
        });

        crate::sidecar::ENV_HANDSHAKE_TIMEOUT_OVERRIDE
            .with(|cell| cell.set(Some(Duration::from_millis(50))));
        let result = env.ensure_sidecar_on(&session, None);
        crate::sidecar::ENV_HANDSHAKE_TIMEOUT_OVERRIDE.with(|cell| cell.set(None));

        assert!(
            result.is_ok(),
            "a None deadline waits past the handshake constant: {result:?}"
        );
        second_responder.join().expect("second handshake responder");
    }

    #[test]
    fn failed_reopen_handshake_keeps_the_previous_advertised_map() {
        let env = Environment::new();
        env.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 1)]);
        env.default_session.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::HelloTransportError,
        );
        let result = env.install_reopened_sidecar_on(
            &env.default_session,
            sidecar,
            0,
            CallDeadline::after(Duration::from_millis(100)),
        );
        assert!(result.is_err(), "the failed handshake abandons the reopen");
        drop(result);
        responder.join().expect("responder");

        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
    }

    #[test]
    fn failed_reopen_restore_connections_keeps_the_previous_advertised_map() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        env.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 1)]);
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        env.default_session.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::RestoreConnectFailure,
        );
        let result = env.install_reopened_sidecar_on(
            &env.default_session,
            sidecar,
            0,
            CallDeadline::after(Duration::from_millis(100)),
        );
        assert!(
            result.is_err(),
            "a failed restore abandons the reopen and installs no channel"
        );
        drop(result);
        responder.join().expect("responder");

        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn failed_establish_has_no_advertisement_and_stores_08001() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 1)],
            HandshakeOutcome::HelloTransportError,
        );
        let outcome = env.finish_establish(&env.default_session, sidecar, plan(), SqlDialect::Tsql);
        responder.join().expect("responder");

        match outcome {
            Ok(EnvReady::HostOnly(failure)) => assert_eq!(failure.sql_state, "08001"),
            other => panic!("expected a host-only 08001 establish, got {other:?}"),
        }
        assert_eq!(env.advertised_info(SQL_GROUP_BY), None);

        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (return_code, _) = crate::odbc::connect::connect(&dbc, "DSN=mock", false);
        assert_eq!(return_code, SQL_ERROR);
        let records = dbc.diags().records();
        assert!(
            records.iter().any(|record| record.state_str() == "08001"),
            "a later connect reports the stored 08001 failure"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[cfg(windows)]
    fn trace_key(endpoint: &str, trace_file: &str) -> crate::config::test_support::TestDriverKey {
        let key = crate::config::test_support::TestDriverKey::new();
        key.set(crate::config::REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(crate::config::REGISTRY_TRANSPORT_ENDPOINT, endpoint);
        key.set(crate::config::REGISTRY_TRACE_FILE, trace_file);
        key
    }

    #[cfg(windows)]
    #[test]
    fn trace_config_is_installed_at_establish_sidecar_before_transport() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");

        // A loaded configuration that fails `grpc_client_plan` (`IM001`) keeps
        // the trace configuration on the host-only environment. A missing
        // token file loads (the credential rule is satisfied) but fails the
        // plan.
        let missing_token = temp.path().join("missing-token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(crate::config::REGISTRY_TRACE_MAX_BYTES, "4096");
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        let env = Environment::new();
        let outcome = env.establish_sidecar().expect("establish");
        match outcome {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "IM001"),
            other => panic!("expected a host-only IM001 establish, got {other:?}"),
        }
        let trace = env.trace_config().expect("trace config installed");
        assert_eq!(trace.file, Some(trace_path.clone()));
        assert_eq!(trace.max_bytes, 4096);

        // A failing transport (`08001`) still leaves the trace configuration on
        // the host-only environment.
        let token = temp.path().join("token");
        std::fs::write(&token, b"trace-token\n").expect("write token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &token.display().to_string(),
        );
        let env = Environment::new();
        let outcome = env.establish_sidecar().expect("establish");
        match outcome {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "08001"),
            other => panic!("expected a host-only 08001 establish, got {other:?}"),
        }
        let trace = env.trace_config().expect("trace config installed");
        assert_eq!(trace.file, Some(trace_path));

        // A `DriverConfig::load()` error leaves no trace configuration.
        let key = crate::config::test_support::TestDriverKey::new();
        key.set(crate::config::REGISTRY_TRACE_FILE, r"C:\trace.log");
        let env = Environment::new();
        let outcome = env.establish_sidecar().expect("establish");
        match outcome {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "IM002"),
            other => panic!("expected a host-only IM002 establish, got {other:?}"),
        }
        assert!(env.trace_config().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn trace_config_carries_the_parsed_setup_schema() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let missing_token = temp.path().join("missing-token");
        let schema_path = temp.path().join("schema.json");
        std::fs::write(
            &schema_path,
            r#"{"version":1,"groups":[{"name":"Connection","properties":[
                {"key":"MyToken","label":"Token","type":"string","secret":true}
            ]}]}"#,
        )
        .expect("write schema");

        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        key.set(
            crate::config::REGISTRY_SETUP_SCHEMA,
            &schema_path.display().to_string(),
        );
        let env = Environment::new();
        let _ = env.establish_sidecar().expect("establish");
        let trace = env.trace_config().expect("trace config");
        assert!(trace.schema.is_some(), "a valid schema is parsed once");

        // Missing, unreadable, relative, and malformed schemas fall back to
        // the seven reserved keys.
        let missing = temp.path().join("missing.json");
        let malformed = temp.path().join("malformed.json");
        std::fs::write(&malformed, b"not json").expect("write malformed");
        let cases = [
            missing.display().to_string(),
            temp.path().display().to_string(),
            "schema.json".to_owned(),
            malformed.display().to_string(),
        ];
        for raw in cases {
            let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
            key.set(
                crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
                &missing_token.display().to_string(),
            );
            key.set(crate::config::REGISTRY_SETUP_SCHEMA, &raw);
            let env = Environment::new();
            let _ = env.establish_sidecar().expect("establish");
            let trace = env.trace_config().expect("trace config");
            assert!(trace.schema.is_none(), "{raw}");
        }
    }

    #[cfg(windows)]
    struct EnvVarGuard {
        name: &'static str,
        previous: Option<std::ffi::OsString>,
    }

    #[cfg(windows)]
    impl EnvVarGuard {
        fn set(name: &'static str, value: &std::ffi::OsStr) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(name, value) };
            Self { name, previous }
        }
    }

    #[cfg(windows)]
    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe {
                match &self.previous {
                    Some(value) => std::env::set_var(self.name, value),
                    None => std::env::remove_var(self.name),
                }
            }
        }
    }

    #[cfg(windows)]
    fn trace_lines(path: &std::path::Path) -> Vec<String> {
        crate::trace::flush_writer();
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[cfg(windows)]
    fn alloc_env_handle() -> SQLHANDLE {
        let mut handle: SQLHANDLE = SQL_NULL_HANDLE;
        // SAFETY: `handle` is writable and the input handle is null.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle)
            },
            SQL_SUCCESS
        );
        handle
    }

    #[cfg(windows)]
    fn free_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live for its type.
        unsafe { crate::odbc::ffi::SQLFreeHandle(handle_type, handle) }
    }

    #[cfg(windows)]
    #[test]
    fn driver_config_load_error_leaves_no_trace_config() {
        {
            let _empty = crate::config::test_support::TestDriverKey::empty();
            let env = Environment::new();
            let outcome = env.establish_sidecar().expect("establish");
            match outcome {
                EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "IM002"),
                other => panic!("expected a host-only IM002 establish, got {other:?}"),
            }
            assert!(env.trace_config().is_none());
        }

        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let key = crate::config::test_support::TestDriverKey::unusable();
        key.set(
            crate::config::REGISTRY_TRACE_FILE,
            &trace_path.display().to_string(),
        );
        let handle = alloc_env_handle();
        assert!(!handle.is_null());
        assert!(!trace_path.exists(), "a load failure is not traced");
        let env_id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        assert!(env.trace_config().is_none());
        assert_eq!(free_handle(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[cfg(windows)]
    #[test]
    fn loaded_config_failing_grpc_client_plan_keeps_trace_config_on_host_only_env() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let missing_token = temp.path().join("missing-token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        let handle = alloc_env_handle();
        assert!(!handle.is_null());
        let env_id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        assert!(env.trace_config().is_some());
        let lines = trace_lines(&trace_path);
        assert_eq!(lines.len(), 1, "one SQLAllocHandle line");
        assert!(
            lines[0].contains(" SQLAllocHandle handle=none:null "),
            "SQLAllocHandle line has the none:null handle"
        );
        assert!(
            lines[0].contains(" rc=SQL_SUCCESS sqlstate=-"),
            "SQLAllocHandle line has SQL_SUCCESS and no SQLSTATE"
        );
        assert_eq!(free_handle(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[cfg(windows)]
    #[test]
    fn transport_establish_failure_keeps_trace_config_on_host_only_env() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let token = temp.path().join("token");
        std::fs::write(&token, b"trace-token\n").expect("write token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &token.display().to_string(),
        );
        let handle = alloc_env_handle();
        assert!(!handle.is_null());
        let env_id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        assert!(env.trace_config().is_some());
        let lines = trace_lines(&trace_path);
        assert_eq!(lines.len(), 1, "one SQLAllocHandle line");
        assert!(
            lines[0].contains(" SQLAllocHandle handle=none:null "),
            "SQLAllocHandle line has the none:null handle"
        );
        assert!(
            lines[0].contains(" rc=SQL_SUCCESS sqlstate=-"),
            "SQLAllocHandle line has SQL_SUCCESS and no SQLSTATE"
        );
        assert_eq!(free_handle(SQL_HANDLE_ENV, handle), SQL_SUCCESS);

        // An `alloc_env` server failure (`HY000`) also keeps the trace config
        // on the host-only environment.
        let env = Environment::new();
        let config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        env.install_trace_config(&config);
        let (sidecar, requests) = test_sidecar();
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            responder_sidecar.dispatch_failure_for_test(IpcError::Server {
                request_id: hello.request_id,
                code: "HY000".to_owned(),
                message: "alloc_env server failure".to_owned(),
            });
        });
        let outcome = env.finish_establish(&env.default_session, sidecar, plan(), SqlDialect::Tsql);
        responder.join().expect("responder");
        match outcome {
            Ok(EnvReady::HostOnly(failure)) => assert_eq!(failure.sql_state, "HY000"),
            other => panic!("expected a host-only HY000 establish, got {other:?}"),
        }
        assert!(env.trace_config().is_some());
    }

    #[cfg(windows)]
    #[test]
    fn launch_failure_or_alloc_env_rejection_rollback_is_not_traced() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let warning_path = temp.path().join("warning.log");
        let _warning = EnvVarGuard::set("FLEX_ODBC_TRACE_FILE", warning_path.as_os_str());
        let key = crate::config::test_support::TestDriverKey::new();
        key.set(crate::config::REGISTRY_PROTOCOL_TYPE, "protobuf");
        let cmd = std::env::var_os("ComSpec")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        // Copy the shell into the temp directory so the launch-path DACL check
        // accepts it (the system copy grants write to package principals).
        let failing =
            crate::platform::security::long_temp_path(temp.path()).join("failing-sidecar.exe");
        std::fs::copy(&cmd, &failing).expect("copy the shell");
        key.set(
            crate::config::REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
            &failing.display().to_string(),
        );
        key.set(crate::config::REGISTRY_SIDECAR_LAUNCH_ARGS, "/c exit 1");
        key.set(crate::config::REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "10000");
        key.set(
            crate::config::REGISTRY_TRACE_FILE,
            &trace_path.display().to_string(),
        );
        let mut handle: SQLHANDLE = SQL_NULL_HANDLE;
        // SAFETY: `handle` is writable and the input handle is null.
        let rc = unsafe {
            crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle)
        };
        assert_eq!(rc, SQL_ERROR);
        assert!(handle.is_null());
        assert!(!trace_path.exists(), "a rolled-back launch is not traced");
        let warning = std::fs::read_to_string(&warning_path).unwrap_or_default();
        assert!(
            warning.contains("SQLAllocHandle(ENV) failed"),
            "the launch failure still emits the ADR 0026 diagnostic line"
        );

        // An `alloc_env` rejection rolls back the environment and writes no
        // trace line.
        let env = Environment::new();
        let config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        env.install_trace_config(&config);
        let (sidecar, requests) = test_sidecar();
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let hello = requests.recv().expect("hello reaches the writer");
            responder_sidecar.dispatch_for_test(response(
                hello.request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    ..Default::default()
                }),
            ));
            let alloc_env = requests.recv().expect("alloc_env reaches the writer");
            responder_sidecar.dispatch_for_test(response(alloc_env.request_id, operation(false)));
        });
        let outcome = env.finish_establish(&env.default_session, sidecar, plan(), SqlDialect::Tsql);
        responder.join().expect("responder");
        assert!(matches!(outcome, Err(EstablishFailure::Rejected(_))));
        assert!(!trace_path.exists());
    }

    #[cfg(windows)]
    #[test]
    fn sql_alloc_handle_env_is_traced_when_connected_or_host_only_after_loaded_config() {
        use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
        use flex_odbc_proto::tonic::codegen::async_trait;
        use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};

        use crate::ipc::grpc::test_support::TestServer;
        use crate::test_certs::TlsIdentity;

        struct OkServer;

        #[async_trait]
        impl SidecarService for OkServer {
            async fn call(
                &self,
                request: TonicRequest<Request>,
            ) -> Result<TonicResponse<Response>, Status> {
                let request = request.into_inner();
                let request_id = request.request_id;
                let body = match request.body {
                    Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                        version: PROTOCOL_VERSION,
                        ..Default::default()
                    }),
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

        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(OkServer, &identity, false);
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let token = temp.path().join("token");
        std::fs::write(&token, b"env-token\n").expect("write token");
        let key = trace_key(server.endpoint(), &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TLS_SERVER_NAME,
            "localhost",
        );
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &token.display().to_string(),
        );
        let _roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");

        let handle = alloc_env_handle();
        assert!(!handle.is_null());
        let env_id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        assert!(env.has_sidecar());
        let lines = trace_lines(&trace_path);
        assert_eq!(lines.len(), 1, "one SQLAllocHandle line");
        assert!(
            lines[0].contains(" SQLAllocHandle handle=none:null "),
            "SQLAllocHandle line has the none:null handle"
        );
        assert!(
            lines[0].contains(" rc=SQL_SUCCESS sqlstate=-"),
            "SQLAllocHandle line has SQL_SUCCESS and no SQLSTATE"
        );
        assert_eq!(free_handle(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[cfg(windows)]
    #[test]
    fn sql_free_handle_env_captures_env_trace_config_and_diag_sink_before_free() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let missing_token = temp.path().join("missing-token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        let env_handle = alloc_env_handle();
        let env_id = handles::from_handle(env_handle).expect("handle");
        let token = env_id;
        let mut dbc: SQLHANDLE = SQL_NULL_HANDLE;
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );

        // Freeing the environment with a live connection is HY010; the line is
        // written after the free with the captured diagnostic sink.
        assert_eq!(free_handle(SQL_HANDLE_ENV, env_handle), SQL_ERROR);
        let lines = trace_lines(&trace_path);
        let free_line = lines
            .iter()
            .rev()
            .find(|line| line.contains(" SQLFreeHandle "))
            .expect("SQLFreeHandle line");
        assert!(
            free_line.contains(&format!(" handle=env:{token} ")),
            "SQLFreeHandle line has the environment handle"
        );
        assert!(
            free_line.contains(" rc=SQL_ERROR sqlstate=HY010"),
            "SQLFreeHandle line has SQL_ERROR and HY010"
        );

        assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        // `SQLFreeHandle` does not clear diagnostics at entry; clear the
        // pre-existing HY010 record so the successful free logs `-`.
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        env.diags().clear();
        assert_eq!(free_handle(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
        let lines = trace_lines(&trace_path);
        let last = lines.last().expect("last line");
        assert!(last.contains(" SQLFreeHandle "), "SQLFreeHandle line");
        assert!(
            last.contains(&format!(" handle=env:{token} ")),
            "SQLFreeHandle line has the environment handle"
        );
        assert!(
            last.contains(" rc=SQL_SUCCESS sqlstate=-"),
            "SQLFreeHandle line has SQL_SUCCESS and no SQLSTATE"
        );
    }

    #[cfg(windows)]
    #[test]
    fn invalid_stale_or_bogus_handle_is_not_traced() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let missing_token = temp.path().join("missing-token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        let env_handle = alloc_env_handle();
        let before = trace_lines(&trace_path).len();

        let bogus = 0xDEAD_BEEFusize as SQLHANDLE;
        let mut text = b"SELECT 1\0".to_vec();
        // SAFETY: the handles are null or bogus and the text is a valid buffer.
        unsafe {
            assert_eq!(
                crate::odbc::ffi::SQLSetEnvAttr(
                    SQL_NULL_HANDLE,
                    crate::odbc::SQL_ATTR_ODBC_VERSION,
                    crate::odbc::SQL_OV_ODBC3 as SQLPOINTER,
                    0,
                ),
                SQL_INVALID_HANDLE
            );
            assert_eq!(
                crate::odbc::ffi::SQLSetEnvAttr(
                    bogus,
                    crate::odbc::SQL_ATTR_ODBC_VERSION,
                    crate::odbc::SQL_OV_ODBC3 as SQLPOINTER,
                    0,
                ),
                SQL_INVALID_HANDLE
            );
            assert_eq!(
                crate::odbc::ffi::SQLExecDirect(
                    SQL_NULL_HANDLE,
                    text.as_mut_ptr(),
                    i32::from(SQL_NTS),
                ),
                SQL_INVALID_HANDLE
            );
            assert_eq!(
                crate::odbc::ffi::SQLExecDirect(bogus, text.as_mut_ptr(), i32::from(SQL_NTS)),
                SQL_INVALID_HANDLE
            );
            assert_eq!(
                crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE),
                SQL_INVALID_HANDLE
            );
            assert_eq!(
                crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, bogus),
                SQL_INVALID_HANDLE
            );
        }
        assert_eq!(trace_lines(&trace_path).len(), before);

        // A freed handle is not traced either.
        assert_eq!(free_handle(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
        let after_free = trace_lines(&trace_path).len();
        // SAFETY: the freed token is passed as a handle; the driver rejects it.
        unsafe {
            assert_eq!(
                crate::odbc::ffi::SQLSetEnvAttr(
                    env_handle,
                    crate::odbc::SQL_ATTR_ODBC_VERSION,
                    crate::odbc::SQL_OV_ODBC3 as SQLPOINTER,
                    0,
                ),
                SQL_INVALID_HANDLE
            );
        }
        assert_eq!(trace_lines(&trace_path).len(), after_free);
    }

    #[cfg(windows)]
    #[test]
    fn live_handle_argument_error_is_traced() {
        let temp = tempfile::tempdir().expect("tempdir");
        let trace_path = temp.path().join("trace.log");
        let missing_token = temp.path().join("missing-token");
        let key = trace_key("https://127.0.0.1:1", &trace_path.display().to_string());
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        let env_handle = alloc_env_handle();
        let env_id = handles::from_handle(env_handle).expect("handle");
        // SAFETY: the output handle is null; the environment handle is live.
        let rc = unsafe {
            crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_DBC, env_handle, std::ptr::null_mut())
        };
        assert_eq!(rc, SQL_INVALID_HANDLE);
        let lines = trace_lines(&trace_path);
        let line = lines.last().expect("line");
        assert!(line.contains(" SQLAllocHandle "), "SQLAllocHandle line");
        assert!(
            line.contains(&format!(" handle=env:{env_id} ")),
            "SQLAllocHandle line has the environment handle"
        );
        assert!(
            line.contains(" rc=SQL_INVALID_HANDLE sqlstate=-"),
            "SQLAllocHandle line has SQL_INVALID_HANDLE and no SQLSTATE"
        );
        assert_eq!(free_handle(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    // --- Session model (Part 2) ---

    fn stub_session(is_default: bool) -> (Arc<Session>, Receiver<Request>) {
        let (sidecar, requests) = test_sidecar();
        let session = Arc::new(Session::create(is_default));
        session.install_sidecar(sidecar, plan(), 0);
        (session, requests)
    }

    fn insert_session(env: &Environment, key: &str, session: &Arc<Session>) {
        session.set_location(key);
        lock(&env.sessions).insert(key.to_owned(), Arc::clone(session));
    }

    fn launch_plan(driver: &str, idle_timeout: Option<Duration>) -> GrpcClientPlan {
        let mut plan = plan();
        plan.idle_timeout = None;
        plan.launch = Some(crate::transport::LaunchPlan {
            key: crate::launcher::LaunchKey {
                driver: driver.to_owned(),
            },
            executable: std::path::PathBuf::from(r"C:\sidecar\mock.exe"),
            args: None,
            launch_timeout: None,
            idle_timeout,
            sha256: None,
        });
        plan
    }

    fn unique_driver(prefix: &str) -> String {
        use std::sync::atomic::AtomicUsize;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        format!("{prefix}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    }

    #[cfg(windows)]
    mod tls_fixture {
        use super::*;
        use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
        use flex_odbc_proto::tonic::codegen::async_trait;
        use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};

        use crate::config::test_support::TestDriverKey;
        use crate::ipc::grpc::test_support::TestServer;
        use crate::ipc::trust_roots::TrustRootsGuard;
        use crate::test_certs::TlsIdentity;

        pub(super) struct OkServer;

        #[async_trait]
        impl SidecarService for OkServer {
            async fn call(
                &self,
                request: TonicRequest<Request>,
            ) -> Result<TonicResponse<Response>, Status> {
                let request = request.into_inner();
                let request_id = request.request_id;
                let body = match request.body {
                    Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                        version: PROTOCOL_VERSION,
                        ..Default::default()
                    }),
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

        pub(super) struct TlsFixture {
            pub(super) server: TestServer,
            pub(super) key: TestDriverKey,
            pub(super) token: std::path::PathBuf,
            pub(super) _identity: TlsIdentity,
            pub(super) _roots: TrustRootsGuard,
            pub(super) _temp: tempfile::TempDir,
        }

        impl TlsFixture {
            pub(super) fn new() -> Self {
                Self::with_default(true)
            }

            pub(super) fn empty_default() -> Self {
                Self::with_default(false)
            }

            fn with_default(create_default: bool) -> Self {
                let identity = TlsIdentity::generate();
                let server = TestServer::start_tls(OkServer, &identity, false);
                let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                    .expect("install the test trust roots");
                let temp = tempfile::tempdir().expect("tempdir");
                let token = temp.path().join("token");
                std::fs::write(&token, b"session-token\n").expect("write token");
                let key = if create_default {
                    let key = TestDriverKey::new();
                    write_connection_values(&key, server.endpoint(), &token);
                    key
                } else {
                    TestDriverKey::empty()
                };
                Self {
                    server,
                    key,
                    token,
                    _identity: identity,
                    _roots: roots,
                    _temp: temp,
                }
            }

            /// Create a second driver key pointing at the same TLS server.
            pub(super) fn add_key(&self, name: &str) -> platform::registry::Key {
                let subkey = self.key.create_subkey(name);
                write_connection_values(&subkey, self.server.endpoint(), &self.token);
                subkey
            }
        }

        fn write_connection_values(
            key: &impl ValueWriter,
            endpoint: &str,
            token: &std::path::Path,
        ) {
            key.write(crate::config::REGISTRY_PROTOCOL_TYPE, "protobuf");
            key.write(crate::config::REGISTRY_TRANSPORT_ENDPOINT, endpoint);
            key.write(
                crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
                &token.display().to_string(),
            );
            key.write(
                crate::config::REGISTRY_TRANSPORT_TLS_SERVER_NAME,
                "localhost",
            );
        }

        trait ValueWriter {
            fn write(&self, name: &str, value: &str);
        }

        impl ValueWriter for TestDriverKey {
            fn write(&self, name: &str, value: &str) {
                self.set(name, value);
            }
        }

        impl ValueWriter for platform::registry::Key {
            fn write(&self, name: &str, value: &str) {
                platform::registry::write_string(self, name, value).expect("write registry value");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn environment_keeps_one_session_per_driver_key() {
        use tls_fixture::TlsFixture;
        let fixture = TlsFixture::new();
        fixture.add_key("flex-odbc-alt");
        fixture.add_key("flex-odbc-alt2");
        let env = Environment::new();
        let alt = RegistryLocation::resolve_production(Some("flex-odbc-alt")).expect("location");
        let first = env.session_for_location(&alt).expect("alt session");
        let same = env.session_for_location(&alt).expect("same alt session");
        assert!(Arc::ptr_eq(&first, &same), "same key reuses one session");
        assert_eq!(env.session_count(), 1);
        assert!(!Arc::ptr_eq(&first, &env.default_session()));

        let alt2 = RegistryLocation::resolve_production(Some("flex-odbc-alt2")).expect("location");
        let second = env.session_for_location(&alt2).expect("alt2 session");
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(env.session_count(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn environment_default_session_is_established_at_alloc_env() {
        use tls_fixture::TlsFixture;
        let fixture = TlsFixture::new();
        fixture.key.set("SqlGetInfo.SQL_GROUP_BY", "1");
        let handle = alloc_env_handle();
        assert!(!handle.is_null());
        let env_id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(handles::EnvId::from(env_id)).expect("env");
        assert!(env.default_session().has_sidecar());
        assert_eq!(
            env.default_session().info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(env.session_count(), 1);
        assert_eq!(free_handle(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[cfg(windows)]
    #[test]
    fn environment_default_launch_failure_fails_alloc_env() {
        let temp = tempfile::tempdir().expect("tempdir");
        let key = crate::config::test_support::TestDriverKey::new();
        key.set(crate::config::REGISTRY_PROTOCOL_TYPE, "protobuf");
        let cmd = std::env::var_os("ComSpec")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        let failing =
            crate::platform::security::long_temp_path(temp.path()).join("failing-sidecar.exe");
        std::fs::copy(&cmd, &failing).expect("copy the shell");
        key.set(
            crate::config::REGISTRY_SIDECAR_LAUNCH_EXECUTABLE,
            &failing.display().to_string(),
        );
        key.set(crate::config::REGISTRY_SIDECAR_LAUNCH_ARGS, "/c exit 1");
        key.set(crate::config::REGISTRY_SIDECAR_LAUNCH_TIMEOUT, "5000");
        let mut handle: SQLHANDLE = SQL_NULL_HANDLE;
        // SAFETY: `handle` is writable and the input handle is null.
        let rc = unsafe {
            crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle)
        };
        assert_eq!(rc, SQL_ERROR);
        assert!(handle.is_null());
    }

    #[cfg(windows)]
    #[test]
    fn environment_default_discovery_failure_leaves_host_only_and_does_not_block_a_second_key() {
        use tls_fixture::TlsFixture;
        let fixture = TlsFixture::empty_default();
        fixture.add_key("flex-odbc-alt");
        let alt = RegistryLocation::resolve_production(Some("flex-odbc-alt")).expect("location");

        // Missing default key -> host-only IM002.
        let env = Environment::new();
        match env.establish_sidecar().expect("establish") {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "IM002"),
            other => panic!("expected host-only IM002, got {other:?}"),
        }
        assert!(!env.has_sidecar());
        let session = env.session_for_location(&alt).expect("alt session");
        assert!(session.has_sidecar(), "the second key still connects");

        // Present but unusable default key -> host-only IM001.
        let default = fixture.key.create_subkey("flex-odbc");
        platform::registry::write_string(
            &default,
            crate::config::REGISTRY_PROTOCOL_TYPE,
            "protobuf",
        )
        .expect("protocol");
        platform::registry::write_string(
            &default,
            crate::config::REGISTRY_TRANSPORT_ENDPOINT,
            "http://127.0.0.1:1",
        )
        .expect("endpoint");
        let env = Environment::new();
        match env.establish_sidecar().expect("establish") {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "IM001"),
            other => panic!("expected host-only IM001, got {other:?}"),
        }
        assert!(env.session_for_location(&alt).expect("alt").has_sidecar());

        // Transport failure on the default key -> host-only 08001.
        platform::registry::write_string(
            &default,
            crate::config::REGISTRY_TRANSPORT_ENDPOINT,
            "https://127.0.0.1:1",
        )
        .expect("endpoint");
        platform::registry::write_string(
            &default,
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &fixture.token.display().to_string(),
        )
        .expect("token");
        platform::registry::write_string(
            &default,
            crate::config::REGISTRY_TRANSPORT_TLS_SERVER_NAME,
            "localhost",
        )
        .expect("tls name");
        let env = Environment::new();
        match env.establish_sidecar().expect("establish") {
            EnvReady::HostOnly(failure) => assert_eq!(failure.sql_state, "08001"),
            other => panic!("expected host-only 08001, got {other:?}"),
        }
        assert!(env.session_for_location(&alt).expect("alt").has_sidecar());
    }

    fn spawn_free_env_responder(
        sidecar: Arc<dyn SidecarClient>,
        requests: Receiver<Request>,
        fail: bool,
    ) -> std::thread::JoinHandle<Vec<Request>> {
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            while let Ok(request) = requests.recv_timeout(Duration::from_secs(5)) {
                let is_free_env = matches!(request.body, Some(request::Body::FreeEnv(_)));
                seen.push(request.clone());
                if fail {
                    sidecar.dispatch_failure_for_test(IpcError::Server {
                        request_id: request.request_id,
                        code: "HY000".to_owned(),
                        message: "free_env failed".to_owned(),
                    });
                } else {
                    sidecar.dispatch_for_test(response(request.request_id, operation(true)));
                }
                if is_free_env {
                    break;
                }
            }
            seen
        })
    }

    #[test]
    fn environment_dissolve_sends_free_env_on_every_open_session() {
        let env = Environment::new();
        let (alt, alt_requests) = stub_session(false);
        insert_session(&env, "alt", &alt);
        let (default_sidecar, default_requests) = test_sidecar();
        env.default_session
            .install_sidecar(default_sidecar, plan(), 0);
        let alt_sidecar = alt.sidecar_handle().expect("alt sidecar");
        let default_responder = spawn_free_env_responder(
            env.default_session.sidecar_handle().unwrap(),
            default_requests,
            false,
        );
        let alt_responder = spawn_free_env_responder(alt_sidecar, alt_requests, false);
        env.dissolve(Duration::from_secs(1));
        let default_seen = default_responder.join().expect("default responder");
        let alt_seen = alt_responder.join().expect("alt responder");
        assert!(
            default_seen
                .iter()
                .any(|request| matches!(request.body, Some(request::Body::FreeEnv(_))))
        );
        assert!(
            alt_seen
                .iter()
                .any(|request| matches!(request.body, Some(request::Body::FreeEnv(_))))
        );
        assert!(!env.default_session.has_sidecar());
        assert!(!alt.has_sidecar());
    }

    #[test]
    fn environment_dissolve_skips_an_idle_closed_session() {
        let env = Environment::new();
        let (default_sidecar, default_requests) = test_sidecar();
        env.default_session
            .install_sidecar(default_sidecar, plan(), 0);
        let (alt, alt_requests) = stub_session(false);
        alt.channel.mark_idle_closed();
        insert_session(&env, "alt", &alt);
        let responder = spawn_free_env_responder(
            env.default_session.sidecar_handle().unwrap(),
            default_requests,
            false,
        );
        env.dissolve(Duration::from_secs(1));
        let seen = responder.join().expect("responder");
        assert!(
            seen.iter()
                .any(|request| matches!(request.body, Some(request::Body::FreeEnv(_))))
        );
        assert!(
            alt_requests.try_recv().is_err(),
            "an idle-closed session sends no free_env"
        );
        assert!(!alt.has_sidecar());
    }

    #[test]
    fn environment_dissolve_gives_each_session_its_own_handshake_deadline() {
        let env = Environment::new();
        let (default_sidecar, default_requests) = test_sidecar();
        env.default_session
            .install_sidecar(default_sidecar, plan(), 0);
        let (alt, alt_requests) = stub_session(false);
        insert_session(&env, "alt", &alt);
        let default_responder = spawn_free_env_responder(
            env.default_session.sidecar_handle().unwrap(),
            default_requests,
            true,
        );
        let alt_sidecar = alt.sidecar_handle().expect("alt sidecar");
        let alt_responder = spawn_free_env_responder(alt_sidecar, alt_requests, false);
        env.dissolve(Duration::from_secs(1));
        let _ = default_responder.join().expect("default responder");
        let alt_seen = alt_responder.join().expect("alt responder");
        assert!(
            alt_seen
                .iter()
                .any(|request| matches!(request.body, Some(request::Body::FreeEnv(_)))),
            "a failed free_env on the first session does not block closing the others"
        );
        assert!(!env.default_session.has_sidecar());
        assert!(!alt.has_sidecar());
    }

    #[test]
    fn environment_restore_connections_reallocates_only_the_sessions_bound_dbcs() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let dbc_default_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("default dbc");
        let dbc_alt_id = handles::alloc_dbc(env_id, WireConnId::new(8)).expect("alt dbc");
        let dbc_default = handles::get_dbc(dbc_default_id).expect("default dbc");
        let dbc_alt = handles::get_dbc(dbc_alt_id).expect("alt dbc");
        let (alt, requests) = stub_session(false);
        dbc_alt.bind_session(Some(Arc::clone(&alt)));
        dbc_alt
            .attributes()
            .record_autocommit(crate::odbc::SQL_AUTOCOMMIT_OFF);
        let sidecar = alt.sidecar_handle().expect("alt sidecar");
        let restore_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let mut seen = Vec::new();
            while let Ok(request) = requests.recv_timeout(Duration::from_secs(5)) {
                if matches!(request.body, Some(request::Body::AllocConnect(_))) {
                    sidecar.dispatch_for_test(response(
                        request.request_id,
                        response::Body::Operation(OperationResponse {
                            success: true,
                            connection_id: 42,
                            ..Default::default()
                        }),
                    ));
                    seen.push(request);
                    break;
                }
            }
            seen
        });
        env.restore_connections_on(
            &alt,
            restore_sidecar.as_ref(),
            0,
            CallDeadline::after(Duration::from_secs(2)),
        )
        .expect("restore");
        let seen = responder.join().expect("responder");
        assert_eq!(seen.len(), 1, "only the bound DBC is re-allocated");
        assert_eq!(dbc_alt.connection_id().get(), 42);
        assert_eq!(dbc_default.connection_id().get(), 7);
        assert_eq!(
            dbc_alt.attributes().autocommit(),
            AutocommitMirror::On,
            "a transparent reopen reverts the mirror to On"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_default_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_alt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[cfg(windows)]
    #[test]
    fn restore_connections_on_frees_the_new_connection_when_the_dbc_is_freed_concurrently() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        let dbc_token = dbc_id.get();
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (alt, requests) = stub_session(false);
        dbc.bind_session(Some(Arc::clone(&alt)));
        let sidecar = alt.sidecar_handle().expect("alt sidecar");
        let restore_sidecar = Arc::clone(&sidecar);
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let (freed_tx, freed_rx) = std::sync::mpsc::channel::<SQLRETURN>();

        let responder = std::thread::spawn(move || {
            let alloc_connect = match requests.recv_timeout(Duration::from_secs(5)) {
                Ok(request) if matches!(request.body, Some(request::Body::AllocConnect(_))) => {
                    request
                }
                Ok(request) => return (None, vec![request]),
                Err(_) => return (None, Vec::new()),
            };
            // Free the DBC after the AllocConnect frame is on the wire and
            // before its reply: the restore is holding the round-trip slot, so
            // the free's teardown notice is deferred and cannot reach the
            // sidecar as a request.
            let freer = std::thread::spawn(move || {
                let rc = free_handle(SQL_HANDLE_DBC, handles::to_handle(dbc_token));
                freed_tx.send(rc).unwrap_or(());
            });
            let free_rc = freed_rx.recv_timeout(Duration::from_secs(5)).ok();
            freer.join().expect("freer");
            sidecar.dispatch_for_test(response(
                alloc_connect.request_id,
                response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 42,
                    ..Default::default()
                }),
            ));
            let mut seen = vec![alloc_connect];
            let limit = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if done_rx.try_recv().is_ok() || std::time::Instant::now() >= limit {
                    break;
                }
                match requests.recv_timeout(Duration::from_millis(100)) {
                    Ok(request) => {
                        sidecar.dispatch_for_test(response(request.request_id, operation(true)));
                        seen.push(request);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            (free_rc, seen)
        });

        let restored = env.restore_connections_on(
            &alt,
            restore_sidecar.as_ref(),
            0,
            CallDeadline::after(Duration::from_secs(2)),
        );
        done_tx.send(()).unwrap_or(());
        let (free_rc, seen) = responder.join().expect("responder");
        assert_eq!(
            free_rc,
            Some(SQL_SUCCESS),
            "the concurrent DBC free succeeds while restore is in flight"
        );
        restored.expect("restore completes");
        let freed_new_id = seen.iter().any(|request| {
            matches!(
                &request.body,
                Some(request::Body::FreeConnect(free)) if free.connection_id == 42
            )
        });
        assert!(
            freed_new_id,
            "the new sidecar receives free_connect for the restored connection id 42"
        );
        assert_eq!(
            dbc.connection_id().get(),
            7,
            "the freed DBC does not keep the new connection id"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn restore_connections_on_restores_a_live_dbc_without_free_connect() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (alt, requests) = stub_session(false);
        dbc.bind_session(Some(Arc::clone(&alt)));
        let sidecar = alt.sidecar_handle().expect("alt sidecar");
        let restore_sidecar = Arc::clone(&sidecar);
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

        let responder = std::thread::spawn(move || {
            let mut seen = Vec::new();
            match requests.recv_timeout(Duration::from_secs(5)) {
                Ok(request) if matches!(request.body, Some(request::Body::AllocConnect(_))) => {
                    sidecar.dispatch_for_test(response(
                        request.request_id,
                        response::Body::Operation(OperationResponse {
                            success: true,
                            connection_id: 42,
                            ..Default::default()
                        }),
                    ));
                    seen.push(request);
                }
                Ok(request) => {
                    seen.push(request);
                    return seen;
                }
                Err(_) => return seen,
            }
            // Once restore has returned, nothing else is sent on the sidecar.
            done_rx.recv_timeout(Duration::from_secs(5)).unwrap_or(());
            if let Ok(request) = requests.try_recv() {
                seen.push(request);
            }
            seen
        });

        env.restore_connections_on(
            &alt,
            restore_sidecar.as_ref(),
            0,
            CallDeadline::after(Duration::from_secs(2)),
        )
        .expect("restore");
        done_tx.send(()).unwrap_or(());
        let seen = responder.join().expect("responder");
        assert_eq!(seen.len(), 1, "a live DBC restore sends only alloc_connect");
        assert!(
            seen.iter()
                .all(|request| !matches!(request.body, Some(request::Body::FreeConnect(_)))),
            "a live DBC is never sent free_connect"
        );
        assert_eq!(dbc.connection_id().get(), 42);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn free_orphaned_restored_connections_frees_a_dbc_freed_after_restore() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (alt, requests) = stub_session(false);
        dbc.bind_session(Some(Arc::clone(&alt)));
        let sidecar = alt.sidecar_handle().expect("alt sidecar");
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let alloc_connect = requests
                .recv_timeout(Duration::from_secs(5))
                .expect("alloc_connect");
            assert!(matches!(
                alloc_connect.body,
                Some(request::Body::AllocConnect(_))
            ));
            responder_sidecar.dispatch_for_test(response(
                alloc_connect.request_id,
                response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 42,
                    ..Default::default()
                }),
            ));
            requests
                .recv_timeout(Duration::from_secs(5))
                .expect("free_connect for the orphaned restored connection")
        });

        let (_, restored) = env
            .restore_connections_on(
                &alt,
                sidecar.as_ref(),
                0,
                CallDeadline::after(Duration::from_secs(2)),
            )
            .expect("restore");
        assert_eq!(restored, vec![(dbc_id.get(), 42)]);
        assert_eq!(dbc.connection_id().get(), 42);

        // Model the reopen window: the channel is closed while the DBC is
        // freed, so the free itself sends no `free_connect`. Re-installing the
        // sidecar is `finish_reopen` making the channel open again before the
        // orphan sweep runs.
        alt.channel.mark_idle_closed();
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        alt.install_sidecar(sidecar, plan(), 0);
        env.free_orphaned_restored_connections(&alt, &restored);

        let free = responder.join().expect("responder");
        assert!(
            matches!(
                &free.body,
                Some(request::Body::FreeConnect(free)) if free.connection_id == 42
            ),
            "the sweep frees the orphaned restored connection id 42"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn environment_free_with_live_connections_is_hy010() {
        let env_id = handles::alloc_env();
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(1)).expect("dbc");
        let env = handles::get_env(env_id).expect("env");
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_ERROR
        );
        assert_eq!(env.diags().records()[0].state_str(), "HY010");
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn environment_releases_every_session_launch_key_on_drop() {
        let driver_default = unique_driver("drop-default");
        let driver_alt = unique_driver("drop-alt");
        let default_plan = launch_plan(&driver_default, None);
        let alt_plan = launch_plan(&driver_alt, None);
        crate::launcher::test_create_entry(default_plan.launch.as_ref().unwrap());
        crate::launcher::test_create_entry(alt_plan.launch.as_ref().unwrap());
        let default_key = crate::launcher::LaunchKey {
            driver: driver_default,
        };
        let alt_key = crate::launcher::LaunchKey { driver: driver_alt };
        assert_eq!(crate::launcher::test_release_count(&default_key), 0);
        assert_eq!(crate::launcher::test_release_count(&alt_key), 0);
        {
            let env = Environment::new();
            let (default_sidecar, _) = test_sidecar();
            env.default_session
                .install_sidecar(default_sidecar, default_plan, 0);
            let (alt, _) = stub_session(false);
            alt.install_sidecar(alt.sidecar_handle().unwrap(), alt_plan, 0);
            insert_session(&env, "alt", &alt);
        }
        assert_eq!(crate::launcher::test_release_count(&default_key), 1);
        assert_eq!(crate::launcher::test_release_count(&alt_key), 1);
    }

    #[test]
    fn environment_release_launcher_releases_each_session_key_once() {
        let driver_default = unique_driver("once-default");
        let driver_alt = unique_driver("once-alt");
        let default_plan = launch_plan(&driver_default, None);
        let alt_plan = launch_plan(&driver_alt, None);
        crate::launcher::test_create_entry(default_plan.launch.as_ref().unwrap());
        crate::launcher::test_create_entry(alt_plan.launch.as_ref().unwrap());
        let default_key = crate::launcher::LaunchKey {
            driver: driver_default,
        };
        let alt_key = crate::launcher::LaunchKey { driver: driver_alt };
        let env = Environment::new();
        let (default_sidecar, _) = test_sidecar();
        env.default_session
            .install_sidecar(default_sidecar, default_plan, 0);
        let (alt, _) = stub_session(false);
        let alt_sidecar = alt.sidecar_handle().expect("alt sidecar");
        alt.install_sidecar(alt_sidecar, alt_plan, 0);
        insert_session(&env, "alt", &alt);
        env.release_launcher();
        env.release_launcher();
        assert_eq!(crate::launcher::test_release_count(&default_key), 1);
        assert_eq!(crate::launcher::test_release_count(&alt_key), 1);
        drop(env);
        assert_eq!(crate::launcher::test_release_count(&default_key), 1);
        assert_eq!(crate::launcher::test_release_count(&alt_key), 1);
    }

    #[test]
    fn environment_sessions_serialize_independently() {
        let env = Environment::new();
        let (session_a, requests_a) = stub_session(false);
        let (session_b, requests_b) = stub_session(false);
        std::thread::scope(|scope| {
            let (done_tx, done_rx) = std::sync::mpsc::channel();
            let env_ref = &env;
            let session_a_ref = &session_a;
            scope.spawn(move || {
                let result = env_ref.request_on(
                    session_a_ref,
                    request::Body::AllocConnect(AllocConnectRequest {}),
                    Some(Duration::from_secs(5)),
                );
                done_tx.send(result.is_ok()).unwrap_or(());
            });
            let request_a = requests_a
                .recv_timeout(Duration::from_secs(5))
                .expect("session A request reaches its writer");
            let sidecar_b = session_b.sidecar_handle().expect("session B sidecar");
            let responder_b = scope.spawn(move || {
                let request_b = requests_b
                    .recv_timeout(Duration::from_secs(5))
                    .expect("session B request reaches its writer");
                sidecar_b.dispatch_for_test(response(request_b.request_id, operation(true)));
            });
            let result_b = env.request_on(
                &session_b,
                request::Body::AllocConnect(AllocConnectRequest {}),
                Some(Duration::from_secs(5)),
            );
            assert!(result_b.is_ok());
            responder_b.join().expect("responder B");
            assert!(
                done_rx.try_recv().is_err(),
                "session A stays blocked while session B completes"
            );
            let sidecar_a = session_a.sidecar_handle().expect("session A sidecar");
            sidecar_a.dispatch_for_test(response(request_a.request_id, operation(true)));
            assert!(
                done_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("A done")
            );
        });
    }

    #[test]
    fn environment_request_id_counter_is_per_session_and_never_moves_backwards() {
        let env = Environment::new();
        let (session_a, requests_a) = stub_session(false);
        let (session_b, requests_b) = stub_session(false);
        let sidecar_a = session_a.sidecar_handle().expect("A sidecar");
        let sidecar_b = session_b.sidecar_handle().expect("B sidecar");
        let responder_a = std::thread::spawn(move || {
            let request = requests_a.recv().expect("A request");
            sidecar_a.dispatch_for_test(response(request.request_id, operation(true)));
            request.request_id
        });
        env.request_on(
            &session_a,
            request::Body::AllocConnect(AllocConnectRequest {}),
            Some(Duration::from_secs(5)),
        )
        .expect("A request");
        assert_eq!(responder_a.join().expect("A responder"), 0);
        let responder_b = std::thread::spawn(move || {
            let request = requests_b.recv().expect("B request");
            sidecar_b.dispatch_for_test(response(request.request_id, operation(true)));
            request.request_id
        });
        env.request_on(
            &session_b,
            request::Body::AllocConnect(AllocConnectRequest {}),
            Some(Duration::from_secs(5)),
        )
        .expect("B request");
        assert_eq!(
            responder_b.join().expect("B responder"),
            0,
            "each session has its own request-id counter"
        );

        // A reopen of session C starts at its retained counter, never 0.
        let session_c = Arc::new(Session::create(false));
        session_c.next_request_id.store(5, Ordering::Relaxed);
        let (sidecar_c, requests_c) = test_sidecar();
        let responder_sidecar_c = Arc::clone(&sidecar_c);
        let responder_c = std::thread::spawn(move || {
            let hello = requests_c.recv().expect("hello");
            assert_eq!(hello.request_id, 5);
            responder_sidecar_c.dispatch_for_test(response(
                hello.request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    ..Default::default()
                }),
            ));
            let alloc_env = requests_c.recv().expect("alloc_env");
            assert_eq!(alloc_env.request_id, 6);
            responder_sidecar_c.dispatch_for_test(response(alloc_env.request_id, operation(true)));
        });
        let result = env.install_reopened_sidecar_on(
            &session_c,
            sidecar_c,
            5,
            CallDeadline::after(Duration::from_millis(200)),
        );
        assert!(result.is_ok(), "reopen installs the sidecar");
        drop(result);
        responder_c.join().expect("C responder");
        assert_eq!(session_c.next_request_id.load(Ordering::Relaxed), 7);
        assert_eq!(
            session_b.next_request_id.load(Ordering::Relaxed),
            1,
            "another session's counter is untouched"
        );
    }

    #[test]
    fn environment_connection_connected_routes_to_the_bound_sessions_launcher_key() {
        let driver_default = unique_driver("connected-default");
        let driver_alt = unique_driver("connected-alt");
        let default_plan = launch_plan(&driver_default, None);
        let alt_plan = launch_plan(&driver_alt, None);
        crate::launcher::test_create_entry(default_plan.launch.as_ref().unwrap());
        crate::launcher::test_create_entry(alt_plan.launch.as_ref().unwrap());
        let default_key = crate::launcher::LaunchKey {
            driver: driver_default,
        };
        let alt_key = crate::launcher::LaunchKey { driver: driver_alt };
        let env = Environment::new();
        let (default_sidecar, _) = test_sidecar();
        env.default_session
            .install_sidecar(default_sidecar, default_plan, 0);
        let (alt, _) = stub_session(false);
        let alt_sidecar = alt.sidecar_handle().expect("alt sidecar");
        alt.install_sidecar(alt_sidecar, alt_plan, 0);
        insert_session(&env, "alt", &alt);

        env.connection_connected_on(&alt);
        assert_eq!(crate::launcher::test_connected_count(&alt_key), Some(1));
        assert_eq!(crate::launcher::test_connected_count(&default_key), Some(0));
        assert!(!alt.channel.is_idle());
        env.connection_connected();
        assert_eq!(crate::launcher::test_connected_count(&default_key), Some(1));
        env.connection_disconnected_on(&alt);
        assert_eq!(crate::launcher::test_connected_count(&alt_key), Some(0));
        assert!(alt.channel.is_idle());
        env.connection_disconnected();
        assert_eq!(crate::launcher::test_connected_count(&default_key), Some(0));
    }

    #[test]
    fn environment_info_override_and_advertisement_are_per_session() {
        let env = Environment::new();
        let (session_a, _) = stub_session(false);
        let (session_b, _) = stub_session(false);
        session_a.install_info_overrides(vec![(SQL_GROUP_BY, InfoValue::SmallInt(1))]);
        session_b.install_info_overrides(vec![(SQL_GROUP_BY, InfoValue::SmallInt(2))]);
        assert_eq!(
            session_a.info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            session_b.info_override(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(2))
        );
        assert_eq!(env.info_override(SQL_GROUP_BY), None);

        session_a.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 3)]);
        session_b.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 4)]);
        assert_eq!(
            session_a.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(3))
        );
        assert_eq!(
            session_b.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(4))
        );
        assert_eq!(env.advertised_info(SQL_GROUP_BY), None);
    }

    #[test]
    fn environment_normalizer_is_per_session() {
        let session_a = Session::create(false);
        let session_b = Session::create(false);
        *lock(&session_a.normalizer) = Arc::new(Normalizer::for_dialect(SqlDialect::Ansi));
        *lock(&session_b.normalizer) = Arc::new(Normalizer::for_dialect(SqlDialect::Postgres));
        assert_eq!(session_a.normalizer().name(), "ansi");
        assert_eq!(session_b.normalizer().name(), "postgres");
        let env = Environment::new();
        assert_eq!(env.normalizer().name(), "tsql");
    }

    #[test]
    fn trace_config_is_per_session_and_follows_the_bound_session() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let temp = tempfile::tempdir().expect("tempdir");
        let default_path = temp.path().join("default.log");
        let alt_path = temp.path().join("alt.log");
        let mut default_config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        default_config.trace_file = Some(default_path.clone());
        env.install_trace_config(&default_config);
        let mut alt_config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        alt_config.trace_file = Some(alt_path.clone());
        let (alt, _) = stub_session(false);
        alt.install_trace_config(&alt_config);
        insert_session(&env, "alt", &alt);

        let env_object = handles::get(env_id.get()).expect("env object");
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&env_object)
                .expect("env trace")
                .file,
            Some(default_path.clone())
        );
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get(dbc_id.get()).expect("dbc object");
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&dbc_object)
                .expect("dbc trace before connect")
                .file,
            Some(default_path.clone())
        );
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.bind_session(Some(Arc::clone(&alt)));
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&dbc_object)
                .expect("bound dbc trace")
                .file,
            Some(alt_path.clone())
        );
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt_object = handles::get(stmt_id.get()).expect("stmt object");
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&stmt_object)
                .expect("stmt trace")
                .file,
            Some(alt_path.clone())
        );
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let implicit_desc = stmt.descriptor_handles()[0];
        let desc_object = handles::get(implicit_desc).expect("stmt descriptor");
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&desc_object)
                .expect("statement descriptor trace")
                .file,
            Some(alt_path.clone())
        );
        let desc_id = handles::alloc_desc(dbc_id).expect("desc");
        let explicit_desc = handles::get(desc_id.get()).expect("desc object");
        assert_eq!(
            crate::odbc::ffi::trace::config_for_object(&explicit_desc)
                .expect("connection descriptor trace")
                .file,
            Some(alt_path.clone())
        );

        // `traced_alloc_env` uses the default session's trace configuration.
        let mut handle = handles::to_handle(env_id.get());
        let rc = crate::odbc::ffi::trace::traced_alloc_env(
            "SQLAllocHandle",
            &mut handle,
            || SQL_SUCCESS,
            || "trace-config-test".to_owned(),
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert!(!trace_lines(&default_path).is_empty());
        assert!(
            trace_lines(&alt_path).is_empty(),
            "the env's trace goes to the default session's file"
        );

        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn environment_non_default_session_sends_set_env_attr_with_the_stored_odbc_version() {
        let env = Environment::new();
        env.set_odbc_version(crate::odbc::SQL_OV_ODBC2);
        let session = Arc::new(Session::create(false));
        let (sidecar, requests) = test_sidecar();
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let hello = requests.recv().expect("hello");
            responder_sidecar.dispatch_for_test(response(
                hello.request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    ..Default::default()
                }),
            ));
            let alloc_env = requests.recv().expect("alloc_env");
            responder_sidecar.dispatch_for_test(response(alloc_env.request_id, operation(true)));
            let mut set_env_attr = requests.recv().expect("set_env_attr");
            match set_env_attr.body.take() {
                Some(request::Body::SetEnvAttr(request)) => {
                    assert_eq!(request.attribute, crate::odbc::SQL_ATTR_ODBC_VERSION);
                    assert_eq!(request.value, i64::from(crate::odbc::SQL_OV_ODBC2));
                }
                other => panic!("expected set_env_attr, got {other:?}"),
            }
            responder_sidecar.dispatch_for_test(response(set_env_attr.request_id, operation(true)));
        });
        let outcome = env.finish_establish(&session, sidecar, plan(), SqlDialect::Tsql);
        responder.join().expect("responder");
        assert!(matches!(outcome, Ok(EnvReady::Connected)));

        // The default session does not send set_env_attr.
        let default_session = Arc::new(Session::create(true));
        let (default_sidecar, default_requests) = test_sidecar();
        let responder_sidecar = Arc::clone(&default_sidecar);
        let responder = std::thread::spawn(move || {
            let hello = default_requests.recv().expect("hello");
            responder_sidecar.dispatch_for_test(response(
                hello.request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    ..Default::default()
                }),
            ));
            let alloc_env = default_requests.recv().expect("alloc_env");
            responder_sidecar.dispatch_for_test(response(alloc_env.request_id, operation(true)));
            assert!(
                default_requests.try_recv().is_err(),
                "the default session sends no set_env_attr"
            );
        });
        let outcome =
            env.finish_establish(&default_session, default_sidecar, plan(), SqlDialect::Tsql);
        assert!(matches!(outcome, Ok(EnvReady::Connected)));
        responder.join().expect("default responder");
    }

    #[test]
    fn environment_process_idle_stop_and_channel_idle_close_are_distinct() {
        // Transport idle close: the channel closes after TransportIdleTimeoutMs
        // with no connected DBC and no request in flight.
        let session = Arc::new(Session::create(false));
        let (sidecar, _) = test_sidecar();
        let mut transport_plan = plan();
        transport_plan.idle_timeout = Some(Duration::from_millis(25));
        session.install_sidecar(sidecar, transport_plan, 0);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while session.has_sidecar() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !session.has_sidecar(),
            "the channel idle-closes on TransportIdleTimeoutMs"
        );

        // Process idle stop: a short SidecarIdleTimeoutMs in the launch plan
        // does not close the channel; that mechanism belongs to the launcher.
        let driver = unique_driver("idle-stop");
        let launch = launch_plan(&driver, Some(Duration::from_millis(25)));
        crate::launcher::test_create_entry(launch.launch.as_ref().unwrap());
        let (launch_sidecar, _) = test_sidecar();
        session.install_sidecar(launch_sidecar, launch, 0);
        std::thread::sleep(Duration::from_millis(120));
        assert!(
            session.has_sidecar(),
            "the channel stays open: process idle stop is a separate mechanism"
        );
        session.shutdown();
    }

    // --- SQLEndTran environment fan-out (ADR 0036) ---

    fn transaction_env(
        supports_txn_capable: bool,
    ) -> (Arc<Environment>, Arc<FakeSidecarClient>, handles::EnvId) {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(response::Body::Hello(HelloResponse {
            version: PROTOCOL_VERSION,
            supports_txn_capable,
            ..Default::default()
        }));
        client.push_reply(operation(true));
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        (env, client, env_id)
    }

    fn connected_dbc(
        env_id: handles::EnvId,
        connection_id: u64,
        manual_commit: bool,
    ) -> (Arc<Connection>, handles::DbcId) {
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(connection_id)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.cache_txn_capable(crate::odbc::SQL_TC_DML);
        dbc.mark_connected();
        if manual_commit {
            dbc.attributes()
                .record_autocommit(crate::odbc::SQL_AUTOCOMMIT_OFF);
        }
        (dbc, dbc_id)
    }

    fn bound_session(
        env: &Environment,
        key: &str,
        supports_txn_capable: bool,
    ) -> (Arc<Session>, Arc<FakeSidecarClient>) {
        let client = Arc::new(FakeSidecarClient::new());
        client.install_capabilities(SidecarCapabilities {
            supports_txn_capable,
            ..Default::default()
        });
        let session = Arc::new(Session::create(false));
        let sidecar: Arc<dyn SidecarClient> = client.clone();
        session.install_sidecar(sidecar, plan(), 0);
        session.set_location(key);
        lock(&env.sessions).insert(key.to_owned(), Arc::clone(&session));
        (session, client)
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

    fn status_reply(
        status: OperationStatus,
        success: bool,
        sql_state: &str,
        message: &str,
    ) -> response::Body {
        response::Body::Operation(OperationResponse {
            success,
            status: status as i32,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            ..Default::default()
        })
    }

    #[test]
    fn end_tran_env_forwards_in_ascending_handle_order_and_skips_ineligible() {
        let (env, client, env_id) = transaction_env(true);
        // Handle ids are allocated in call order; connection ids are reversed
        // to prove the fan-out follows handle-id order.
        let (first, _first_id) = connected_dbc(env_id, 30, true);
        let (second, _second_id) = connected_dbc(env_id, 10, true);
        let (mirror_on, _mirror_on_id) = connected_dbc(env_id, 20, false);
        let (unconnected, _unconnected_id) = connected_dbc(env_id, 40, true);
        unconnected.take_connected();
        let (_freed, freed_id) = connected_dbc(env_id, 50, true);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(freed_id.get())),
            SQL_SUCCESS
        );
        let (session, _alt_client) = bound_session(&env, "alt", false);
        let (incapable, _incapable_id) = connected_dbc(env_id, 60, true);
        incapable.bind_session(Some(Arc::clone(&session)));

        client.push_reply(operation(true));
        client.push_reply(operation(true));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            end_tran_requests(&client),
            vec![
                (30, EndTranOperation::Commit as i32),
                (10, EndTranOperation::Commit as i32),
            ]
        );
        assert!(first.diags().is_empty());
        assert!(second.diags().is_empty());
        assert!(mirror_on.diags().is_empty());
        assert!(env.diags().is_empty());
    }

    #[test]
    fn end_tran_env_with_no_eligible_connection_is_a_local_success() {
        let (env, client, env_id) = transaction_env(true);
        let (_dbc, _id) = connected_dbc(env_id, 1, false);
        env.diags().set(SqlState::GeneralError, 0, "stale");
        assert_eq!(env.end_tran(SQL_ROLLBACK), SQL_SUCCESS);
        assert!(end_tran_requests(&client).is_empty());
        assert!(env.diags().is_empty());

        let host_only = Environment::new();
        assert_eq!(host_only.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert!(host_only.diags().is_empty());
    }

    #[test]
    fn end_tran_env_continues_after_failure_cancel_and_malformed_replies() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        let (second, _second_id) = connected_dbc(env_id, 2, true);
        let (third, _third_id) = connected_dbc(env_id, 3, true);
        client.push_reply(status_reply(
            OperationStatus::Error,
            false,
            "40001",
            "serialization failure",
        ));
        client.push_failure(IpcError::Cancelled);
        client.push_reply(response::Body::Attribute(Default::default()));

        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(end_tran_requests(&client).len(), 3);
        assert_eq!(first.diags().records()[0].state_str(), "40001");
        assert_eq!(second.diags().records()[0].state_str(), "HY008");
        assert_eq!(third.diags().records()[0].state_str(), "HY000");
        let env_records = env.diags().records();
        assert_eq!(env_records.len(), 1);
        assert_eq!(env_records[0].state_str(), "40001");
        assert_eq!(client.shutdown_count(), 0);
    }

    #[test]
    fn end_tran_env_timeout_stops_the_fan_out() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        let (second, _second_id) = connected_dbc(env_id, 2, true);
        client.push_failure(IpcError::Timeout { deadline_ms: 1 });

        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(end_tran_requests(&client).len(), 1);
        assert_eq!(first.diags().records()[0].state_str(), "HYT01");
        assert!(second.diags().is_empty());
        assert_eq!(env.diags().records()[0].state_str(), "HYT01");
        assert_eq!(client.shutdown_count(), 0);
    }

    #[test]
    fn end_tran_env_transport_failure_marks_only_that_session() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        let (second, _second_id) = connected_dbc(env_id, 2, true);
        let (session, alt_client) = bound_session(&env, "alt", true);
        let (third, _third_id) = connected_dbc(env_id, 3, true);
        third.bind_session(Some(Arc::clone(&session)));

        client.push_failure(IpcError::Closed);
        alt_client.push_reply(operation(true));

        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            end_tran_requests(&client),
            vec![(1, EndTranOperation::Commit as i32)]
        );
        assert_eq!(
            end_tran_requests(&alt_client),
            vec![(3, EndTranOperation::Commit as i32)]
        );
        assert_eq!(first.diags().records()[0].state_str(), "08007");
        assert_eq!(second.diags().records()[0].state_str(), "08007");
        assert!(third.diags().is_empty());
        assert_eq!(client.shutdown_count(), 1);
        assert_eq!(alt_client.shutdown_count(), 0);
        assert_eq!(env.diags().records()[0].state_str(), "08007");
    }

    #[test]
    fn end_tran_env_aggregates_warning_and_error_precedence() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        let (second, _second_id) = connected_dbc(env_id, 2, true);
        client.push_reply(status_reply(
            OperationStatus::SuccessWithInfo,
            true,
            "01000",
            "warning one",
        ));
        client.push_reply(status_reply(
            OperationStatus::SuccessWithInfo,
            true,
            "01000",
            "warning two",
        ));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_SUCCESS_WITH_INFO);
        assert_eq!(env.diags().records()[0].state_str(), "01000");
        assert_eq!(env.diags().records()[0].message, "warning one");
        assert_eq!(first.diags().records()[0].message, "warning one");
        assert_eq!(second.diags().records()[0].message, "warning two");

        // An error beats a warning even when the warning came first.
        first.take_connected();
        second.take_connected();
        let (third, _third_id) = connected_dbc(env_id, 3, true);
        let (fourth, _fourth_id) = connected_dbc(env_id, 4, true);
        client.push_reply(status_reply(
            OperationStatus::SuccessWithInfo,
            true,
            "01000",
            "warning three",
        ));
        client.push_reply(status_reply(
            OperationStatus::Error,
            false,
            "40002",
            "integrity constraint",
        ));
        assert_eq!(env.end_tran(SQL_ROLLBACK), SQL_ERROR);
        assert_eq!(env.diags().records()[0].state_str(), "40002");
        assert_eq!(third.diags().records()[0].state_str(), "01000");
        assert_eq!(fourth.diags().records()[0].state_str(), "40002");
    }

    #[test]
    fn end_tran_env_skips_a_connection_freed_or_disconnected_during_fan_out() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        let (_freed, freed_id) = connected_dbc(env_id, 2, true);
        let (disconnected, _disconnected_id) = connected_dbc(env_id, 3, true);
        let freed_raw = freed_id.get();
        let disconnected_dbc = Arc::clone(&disconnected);
        client.set_on_request(move |body| {
            if matches!(body, request::Body::EndTran(_)) {
                assert_eq!(
                    handles::free(SQL_HANDLE_DBC, handles::to_handle(freed_raw)),
                    SQL_SUCCESS
                );
                disconnected_dbc.take_connected();
            }
        });
        client.push_reply(operation(true));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            end_tran_requests(&client),
            vec![(1, EndTranOperation::Commit as i32)]
        );
        assert!(first.diags().is_empty());
    }

    #[test]
    fn end_tran_env_need_data_connection_is_hy010_and_continues() {
        let (env, client, env_id) = transaction_env(true);
        let (need_data, need_data_id) = connected_dbc(env_id, 1, true);
        let (other, _other_id) = connected_dbc(env_id, 2, true);
        let stmt_id = handles::alloc_stmt(need_data_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        stmt.begin_data_at_execution(crate::odbc::handles::statement::DataAtExecutionState::new(
            crate::odbc::handles::statement::DataAtExecutionTarget::Direct("select ?".to_owned()),
            Vec::new(),
            vec![1],
        ));
        client.push_reply(operation(true));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            end_tran_requests(&client),
            vec![(2, EndTranOperation::Commit as i32)]
        );
        assert_eq!(need_data.diags().records()[0].state_str(), "HY010");
        assert!(other.diags().is_empty());
        assert_eq!(env.diags().records()[0].state_str(), "HY010");
    }

    fn orphan_frames(client: &FakeSidecarClient) -> Vec<&'static str> {
        client
            .requests()
            .into_iter()
            .map(|(_, body)| match body {
                request::Body::Hello(_) => "hello",
                request::Body::AllocEnv(_) => "alloc_env",
                request::Body::Disconnect(_) => "disconnect",
                request::Body::FreeConnect(_) => "free_connect",
                request::Body::FreeStmt(_) => "free_stmt",
                request::Body::AllocConnect(_) => "alloc_connect",
                request::Body::EndTran(_) => "end_tran",
                _ => "other",
            })
            .collect()
    }

    fn free_stmt_ids(client: &FakeSidecarClient) -> Vec<(u64, u64)> {
        client
            .requests()
            .into_iter()
            .filter_map(|(_, body)| match body {
                request::Body::FreeStmt(free) => Some((free.connection_id, free.statement_id)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn teardown_orphans_are_resent_before_the_next_request_on_their_session() {
        let (env, client, env_id) = transaction_env(false);
        let (dbc, _dbc_id) = connected_dbc(env_id, 1, false);

        env.default_session()
            .record_connection_teardown_orphan(7, ConnectionTeardownKind::FreeConnect);
        client.push_notify_outcome(NotifyOutcome::Sent);
        client.push_reply(operation(true));
        let reply = env.request_with_connection(
            &dbc,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: EndTranOperation::Commit as i32,
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&client),
            vec!["hello", "alloc_env", "free_connect", "end_tran"],
            "another connection's request resends the session orphan before its frame"
        );

        env.default_session()
            .record_connection_teardown_orphan(8, ConnectionTeardownKind::Disconnect);
        client.push_notify_outcome(NotifyOutcome::Sent);
        client.push_reply(operation(true));
        let reply = env.request(request::Body::AllocConnect(AllocConnectRequest {}), None);
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_connect",
                "end_tran",
                "disconnect",
                "alloc_connect"
            ],
            "a session-scoped request resends the orphan before its frame"
        );

        let (alt_session, alt_client) = bound_session(&env, "alt", false);
        env.default_session()
            .record_connection_teardown_orphan(11, ConnectionTeardownKind::FreeConnect);
        alt_client.push_reply(operation(true));
        let reply = env.request_on(
            &alt_session,
            request::Body::AllocConnect(AllocConnectRequest {}),
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&alt_client),
            vec!["alloc_connect"],
            "a different session's request does not resend another session's orphan"
        );
    }

    #[test]
    fn statement_orphans_are_scoped_to_their_connection() {
        let (env, client, env_id) = transaction_env(false);
        let (first, _first_id) = connected_dbc(env_id, 1, false);
        let (second, _second_id) = connected_dbc(env_id, 2, false);

        first.record_pending_statement_free(41);
        env.default_session()
            .record_connection_teardown_orphan(9, ConnectionTeardownKind::FreeConnect);

        client.push_notify_outcome(NotifyOutcome::Sent);
        client.push_reply(operation(true));
        let reply = env.request_with_connection(
            &second,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: EndTranOperation::Commit as i32,
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&client),
            vec!["hello", "alloc_env", "free_connect", "end_tran"],
            "connection 2's request resends the session orphan but not connection 1's statement orphan"
        );
        assert_eq!(first.pending_statement_frees(), vec![41]);
        assert!(free_stmt_ids(&client).is_empty());

        client.push_notify_outcome(NotifyOutcome::Sent);
        client.push_reply(operation(true));
        let reply = env.request_with_connection(
            &first,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: EndTranOperation::Commit as i32,
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_connect",
                "end_tran",
                "free_stmt",
                "end_tran"
            ],
            "connection 1's request resends its statement orphan before its frame"
        );
        assert_eq!(free_stmt_ids(&client), vec![(1, 41)]);
        assert!(first.pending_statement_frees().is_empty());
    }

    #[test]
    fn deferred_free_stmt_resend_success_clears_the_statement_orphan() {
        let (env, client, env_id) = transaction_env(false);
        let (dbc, _dbc_id) = connected_dbc(env_id, 1, false);

        dbc.record_pending_statement_free(41);
        client.push_notify_outcome(NotifyOutcome::Deferred);
        client.push_reply(operation(true));
        let reply = env.request_with_connection(
            &dbc,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: EndTranOperation::Commit as i32,
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            dbc.pending_statement_frees(),
            vec![41],
            "a deferred resend keeps the orphan until the write completes"
        );
        assert!(client.has_deferred_reporter());

        client.fire_deferred_success();
        assert!(
            dbc.pending_statement_frees().is_empty(),
            "a successful deferred free_stmt resend clears its orphan"
        );

        client.push_reply(operation(true));
        let reply = env.request_with_connection(
            &dbc,
            |connection_id| {
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation: EndTranOperation::Commit as i32,
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            orphan_frames(&client),
            vec!["hello", "alloc_env", "free_stmt", "end_tran", "end_tran"],
            "the cleared statement orphan is not resent again"
        );
    }

    #[test]
    fn freed_connection_ids_are_pruned_once_their_deferred_disconnect_resolves() {
        let session = Session::create(false);

        session.mark_connection_freed(1);
        assert_eq!(
            session.freed_connection_count(),
            0,
            "a freed id with no deferred disconnect outstanding keeps no marker"
        );

        for connection_id in 1..=64 {
            session.begin_deferred_disconnect(connection_id);
            session.mark_connection_freed(connection_id);
            session.record_connection_teardown_orphan(
                connection_id,
                ConnectionTeardownKind::Disconnect,
            );
            assert!(
                session.pending_connection_teardowns().is_empty(),
                "the freed id supersedes a disconnect failure while the notice is outstanding"
            );
            assert_eq!(session.freed_connection_count(), 1);
            session.finish_deferred_disconnect(connection_id);
            assert_eq!(
                session.freed_connection_count(),
                0,
                "the freed id is pruned once its deferred disconnect resolves"
            );
        }
    }

    #[test]
    fn finish_deferred_disconnect_without_begin_is_a_no_op() {
        let session = Session::create(false);

        session.begin_deferred_disconnect(1);
        session.mark_connection_freed(1);
        assert_eq!(session.freed_connection_count(), 1);

        session.finish_deferred_disconnect(2);
        assert_eq!(
            session.freed_connection_count(),
            1,
            "finishing an unknown connection id leaves tracked state untouched"
        );

        session.finish_deferred_disconnect(1);
        assert_eq!(
            session.freed_connection_count(),
            0,
            "the tracked connection id still resolves normally"
        );
    }

    #[test]
    fn freed_connection_marker_survives_until_the_last_deferred_disconnect_finishes() {
        let session = Session::create(false);

        session.begin_deferred_disconnect(7);
        session.begin_deferred_disconnect(7);
        session.mark_connection_freed(7);
        assert_eq!(session.freed_connection_count(), 1);

        session.finish_deferred_disconnect(7);
        assert_eq!(
            session.freed_connection_count(),
            1,
            "the freed marker is retained while a deferred disconnect remains"
        );

        session.finish_deferred_disconnect(7);
        assert_eq!(
            session.freed_connection_count(),
            0,
            "the freed marker is pruned once the last deferred disconnect finishes"
        );
    }

    #[test]
    fn failed_deferred_notice_records_the_orphan_and_08s01() {
        let (env, client, env_id) = transaction_env(false);
        let (dbc, _dbc_id) = connected_dbc(env_id, 1, false);
        let connection = Arc::clone(&dbc);
        let statement_id = 55;

        client.push_notify_outcome(NotifyOutcome::Deferred);
        let outcome = env.notify_with_orphan(
            "free_stmt",
            &dbc,
            |connection_id| {
                request::Body::FreeStmt(FreeStmtRequest {
                    connection_id,
                    statement_id,
                })
            },
            Some(super::super::TEARDOWN_TIMEOUT),
            Box::new(move |_frame, error| {
                if error.is_some() {
                    connection.record_pending_statement_free(statement_id);
                }
            }),
        );
        assert_eq!(outcome, NotifyOutcome::Deferred);
        assert!(dbc.pending_statement_frees().is_empty());
        assert!(
            env.diags()
                .records()
                .iter()
                .all(|record| record.state_str() != "08S01")
        );
        assert!(client.has_deferred_reporter());

        client.fire_deferred_reporter(&IpcError::Closed);
        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);
        assert!(
            env.diags()
                .records()
                .iter()
                .any(|record| record.state_str() == "08S01"),
            "the failed deferred notice posts 08S01 on the environment"
        );

        let session = env.default_session();
        let reporter_session = Arc::clone(&session);
        client.push_notify_outcome(NotifyOutcome::Deferred);
        let outcome = env.notify_on_with_orphan(
            &session,
            "free_connect",
            12,
            |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
            Some(super::super::TEARDOWN_TIMEOUT),
            Box::new(move |_frame, error| {
                if error.is_some() {
                    reporter_session
                        .record_connection_teardown_orphan(12, ConnectionTeardownKind::FreeConnect);
                }
            }),
        );
        assert_eq!(outcome, NotifyOutcome::Deferred);
        assert!(session.pending_connection_teardowns().is_empty());
        client.fire_deferred_reporter(&IpcError::Closed);
        assert_eq!(
            session.pending_connection_teardowns(),
            vec![(12, ConnectionTeardownKind::FreeConnect)]
        );

        // A deferred notice that reports no failure records neither an orphan
        // nor a diagnostic.
        let before = env
            .diags()
            .records()
            .iter()
            .filter(|record| record.state_str() == "08S01")
            .count();
        client.push_notify_outcome(NotifyOutcome::Deferred);
        let outcome = env.notify_on(
            &session,
            "free_connect",
            13,
            |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
            Some(super::super::TEARDOWN_TIMEOUT),
        );
        assert_eq!(outcome, NotifyOutcome::Deferred);
        assert_eq!(
            session.pending_connection_teardowns(),
            vec![(12, ConnectionTeardownKind::FreeConnect)]
        );
        assert_eq!(
            env.diags()
                .records()
                .iter()
                .filter(|record| record.state_str() == "08S01")
                .count(),
            before,
            "a deferred write that does not fail posts nothing"
        );
    }

    #[test]
    fn end_tran_env_skips_txn_capable_none_and_forwards_other_values() {
        let (env, client, env_id) = transaction_env(true);
        let (capable, _capable_id) = connected_dbc(env_id, 1, true);
        capable.cache_txn_capable(crate::odbc::SQL_TC_ALL);
        let (none, _none_id) = connected_dbc(env_id, 2, true);
        none.cache_txn_capable(crate::odbc::SQL_TC_NONE);
        let (_dml, _dml_id) = connected_dbc(env_id, 3, true);
        client.push_reply(operation(true));
        client.push_reply(operation(true));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            end_tran_requests(&client),
            vec![
                (1, EndTranOperation::Commit as i32),
                (3, EndTranOperation::Commit as i32),
            ]
        );
        assert!(none.diags().is_empty());
    }

    #[test]
    fn end_tran_env_txn_capable_query_failure_is_recorded_and_continues() {
        let (env, client, env_id) = transaction_env(true);
        let (failing, _failing_id) = connected_dbc(env_id, 1, true);
        failing.clear_dbms_cache();
        let (other, _other_id) = connected_dbc(env_id, 2, true);
        client.push_reply(response::Body::GetInfo(flex_odbc_proto::GetInfoResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: "query refused".to_owned(),
            ..Default::default()
        }));
        client.push_reply(operation(true));
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(failing.diags().records()[0].state_str(), "42000");
        assert!(other.diags().is_empty());
        assert_eq!(env.diags().records()[0].state_str(), "42000");
        assert_eq!(
            end_tran_requests(&client),
            vec![(2, EndTranOperation::Commit as i32)]
        );
        assert_eq!(client.shutdown_count(), 0);
    }

    #[test]
    fn end_tran_env_txn_capable_query_transport_failure_marks_the_session() {
        let (env, client, env_id) = transaction_env(true);
        let (first, _first_id) = connected_dbc(env_id, 1, true);
        first.clear_dbms_cache();
        let (second, _second_id) = connected_dbc(env_id, 2, true);
        client.push_failure(IpcError::Closed);
        assert_eq!(env.end_tran(SQL_COMMIT), SQL_ERROR);
        assert_eq!(first.diags().records()[0].state_str(), "08007");
        assert_eq!(second.diags().records()[0].state_str(), "08007");
        assert_eq!(env.diags().records()[0].state_str(), "08007");
        assert!(end_tran_requests(&client).is_empty());
        assert_eq!(client.shutdown_count(), 1);
    }

    /// A connector that returns the first sidecar immediately and blocks the
    /// reopen (the second call) until the test releases it.
    struct BlockingReopenConnector {
        first: Mutex<Option<Arc<Sidecar>>>,
        second: Mutex<Option<Arc<Sidecar>>>,
        started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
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

    fn answer_handshake_and_return_requests(
        sidecar: &Sidecar,
        requests: Receiver<Request>,
    ) -> Receiver<Request> {
        let hello = requests.recv().expect("hello reaches the writer");
        sidecar.dispatch_for_test(response(
            hello.request_id,
            response::Body::Hello(HelloResponse {
                version: PROTOCOL_VERSION,
                ..Default::default()
            }),
        ));
        let alloc_env = requests.recv().expect("alloc_env reaches the writer");
        sidecar.dispatch_for_test(response(alloc_env.request_id, operation(true)));
        requests
    }

    /// A cancel during the reopen wait trips the queued request on the session,
    /// returns `NoOperation` (no frame can be sent on a non-open channel), and
    /// the request returns `Cancelled` without writing its frame.
    #[test]
    fn cancel_during_a_reopen_trips_the_queued_request_and_cancels_it_without_a_frame() {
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
        let env = Arc::new(Environment::with_connector(connector));
        let first_responder = spawn_handshake_responder(
            Arc::clone(&first),
            first_requests,
            Vec::new(),
            HandshakeOutcome::Success,
        );
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        first_responder.join().expect("first handshake responder");

        let session = env.default_session();
        session.channel.mark_idle_closed();

        let second_sidecar = Arc::clone(&second);
        let second_responder = std::thread::spawn(move || {
            answer_handshake_and_return_requests(&second_sidecar, second_requests)
        });
        let request_env = Arc::clone(&env);
        let request_session = Arc::clone(&session);
        let request = std::thread::spawn(move || {
            request_env.request_on(
                &request_session,
                request::Body::Connect(flex_odbc_proto::ConnectRequest {
                    connection_id: 7,
                    connection_string: String::new(),
                    auth: None,
                }),
                Some(Duration::from_millis(200)),
            )
        });
        started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the request enters the reopen connector");
        let outcome = env.cancel_on(&session, || CancelTarget::Connection(7));
        assert_eq!(
            outcome,
            CancelOutcome::NoOperation,
            "cancel on a non-open channel sends no frame"
        );
        release_tx.send(()).expect("release the reopen");
        let result = request.join().expect("request thread");
        let second_requests = second_responder.join().expect("second handshake responder");
        assert!(
            matches!(&result, Err(IpcError::Cancelled)),
            "a cancel during the reopen must cancel the request; ok={}",
            result.is_ok()
        );
        assert!(
            second_requests.try_recv().is_err(),
            "the cancelled request must not write its Connect frame"
        );
    }

    /// A connection-scope `SQLSetConnectAttr` registers with statement id `0`;
    /// a DBC cancel during the reopen still trips it and the request returns
    /// `Cancelled` without writing its frame.
    #[test]
    fn connection_scope_set_attribute_cancel_during_a_reopen_returns_cancelled_without_a_frame() {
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
        let env = Arc::new(Environment::with_connector(connector));
        let first_responder = spawn_handshake_responder(
            Arc::clone(&first),
            first_requests,
            Vec::new(),
            HandshakeOutcome::Success,
        );
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        first_responder.join().expect("first handshake responder");

        let session = env.default_session();
        session.channel.mark_idle_closed();

        let second_sidecar = Arc::clone(&second);
        let second_responder = std::thread::spawn(move || {
            answer_handshake_and_return_requests(&second_sidecar, second_requests)
        });
        let request_env = Arc::clone(&env);
        let request_session = Arc::clone(&session);
        let request = std::thread::spawn(move || {
            request_env.request_on(
                &request_session,
                request::Body::SetAttribute(flex_odbc_proto::SetAttributeRequest {
                    scope: flex_odbc_proto::AttributeScope::Connection as i32,
                    connection_id: 7,
                    statement_id: 0,
                    attribute: 0,
                    value: Some(flex_odbc_proto::set_attribute_request::Value::Integer(1)),
                }),
                Some(Duration::from_millis(200)),
            )
        });
        started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the request enters the reopen connector");
        let outcome = env.cancel_on(&session, || CancelTarget::Connection(7));
        assert_eq!(
            outcome,
            CancelOutcome::NoOperation,
            "cancel on a non-open channel sends no frame"
        );
        release_tx.send(()).expect("release the reopen");
        let result = request.join().expect("request thread");
        let second_requests = second_responder.join().expect("second handshake responder");
        assert!(
            matches!(&result, Err(IpcError::Cancelled)),
            "a DBC cancel during the reopen must cancel a connection-scope attribute request; ok={}",
            result.is_ok()
        );
        assert!(
            second_requests.try_recv().is_err(),
            "the cancelled request must not write its SetAttribute frame"
        );
    }

    #[path = "../../weak_restore_tests.rs"]
    mod weak_restore;
}
