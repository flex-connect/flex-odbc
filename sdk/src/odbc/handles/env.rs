//! Environment handle.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flex_odbc_proto::{AllocConnectRequest, FreeEnvRequest, GetInfoValue, request, response};

use crate::config::DriverConfig;
use crate::error::{
    ConfigError, EstablishOutcome, IpcError, ReestablishError, SidecarError, TransportError,
    classify,
};
use crate::launcher;
use crate::odbc::auth::{AuthCapabilities, Seams};
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::info::InfoValue;
use crate::odbc::sql_normalize::{Normalizer, SqlDialect};
use crate::odbc::{
    SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQLINTEGER, SQLRETURN, SQLSMALLINT,
    SQLUSMALLINT,
};
use crate::session::{CallDeadline, bounded_instant};
use crate::sidecar::{
    self, CancelOutcome, CancelTarget, EstablishFailure, NotifyOutcome, Sidecar,
    SidecarCapabilities, TeardownFailureReporter,
};
use crate::transport::GrpcClientPlan;

use super::channel::{Active, Channel, Reopen, Reservation};
use super::connection::Connection;
use super::ids::WireConnId;
use super::lock;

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

pub struct Environment {
    odbc_version: Mutex<SQLINTEGER>,
    /// Connections allocated under this environment.
    connections: Mutex<HashSet<usize>>,
    /// The single channel and its idle-close lifecycle.
    channel: Arc<Channel>,
    /// The configuration failure that prevented spawning a sidecar, if any.
    /// A failed environment is host-only and every connect reports this.
    config_failure: Mutex<Option<ConfigFailure>>,
    /// The per-driver `SQLGetInfo` overrides read with the driver configuration
    /// at allocation. Read once per environment; a later registry edit affects
    /// only a later environment.
    info_overrides: Mutex<Vec<(SQLUSMALLINT, InfoValue)>>,
    /// The validated hello advertisement, environment-scoped like the
    /// overrides and kept across an idle close/reopen (ADR 0028).
    advertised_info: Mutex<BTreeMap<SQLUSMALLINT, InfoValue>>,
    diags: DiagSink,
    next_request_id: AtomicU64,
    /// The launcher was released once, on free or drop.
    launcher_released: AtomicBool,
    /// The OAuth2 seams captured when the environment was allocated.
    seams: Seams,
    /// The default normalizer from the resolved driver key's `SqlDialect`.
    normalizer: Mutex<Arc<Normalizer>>,
}

impl Environment {
    pub(super) fn new() -> Self {
        Self {
            odbc_version: Mutex::new(crate::odbc::SQL_OV_ODBC3),
            connections: Mutex::new(HashSet::new()),
            channel: Arc::new(Channel::new()),
            config_failure: Mutex::new(None),
            info_overrides: Mutex::new(Vec::new()),
            advertised_info: Mutex::new(BTreeMap::new()),
            diags: DiagSink::new(),
            next_request_id: AtomicU64::new(0),
            launcher_released: AtomicBool::new(false),
            seams: Seams::capture(),
            normalizer: Mutex::new(Arc::new(Normalizer::for_dialect(SqlDialect::Tsql))),
        }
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
    }

    /// Connections allocated under this environment.
    pub fn connections(&self) -> &Mutex<HashSet<usize>> {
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

    /// Install the per-driver `SQLGetInfo` overrides read with the driver
    /// configuration.
    pub(crate) fn install_info_overrides(&self, overrides: Vec<(SQLUSMALLINT, InfoValue)>) {
        *lock(&self.info_overrides) = overrides;
    }

    /// The installed override for `info_type`, if any.
    ///
    /// This is host-local configuration state, not a capability read: it is
    /// available on a host-only environment whose configuration loaded but
    /// whose sidecar failed to establish.
    pub fn info_override(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        lock(&self.info_overrides)
            .iter()
            .find(|(id, _)| *id == info_type)
            .map(|(_, value)| value.clone())
    }

    /// The validated hello advertisement for `info_type`, if any.
    ///
    /// Environment configuration state like the override map: it survives an
    /// idle close and is replaced when a reopened channel is installed.
    pub fn advertised_info(&self, info_type: SQLUSMALLINT) -> Option<InfoValue> {
        lock(&self.advertised_info).get(&info_type).cloned()
    }

    /// Validate the sidecar's hello advertisement and install the map.
    pub(crate) fn install_advertised_info_values(
        &self,
        supports_get_info_advertisement: bool,
        values: &[GetInfoValue],
    ) {
        let map =
            crate::odbc::info::advertised_info_values(supports_get_info_advertisement, values);
        *lock(&self.advertised_info) = map;
    }

    /// Install the advertisement a newly installed sidecar advertised.
    fn install_advertised_info_from(&self, sidecar: &Sidecar) {
        self.install_advertised_info_values(
            sidecar.capabilities().supports_get_info_advertisement,
            &sidecar.get_info_values(),
        );
    }

    /// Connect the sidecar for an environment and run the handshake and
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
        let loaded = match DriverConfig::load() {
            Ok(loaded) => loaded,
            Err(error) => return Ok(self.host_only_config(&error)),
        };
        // The override map follows a loaded configuration. It is installed
        // before transport establishment so an establish failure (`08001`)
        // keeps it; a discovery failure above has no map and reports the
        // built-in values.
        self.install_info_overrides(loaded.config.info_overrides.clone());
        let sql_dialect = loaded.config.sql_dialect;

        let plan = match loaded.config.grpc_client_plan(&loaded.base) {
            Ok(plan) => plan,
            Err(error) => {
                // Local material and credential defects are IM001, not an
                // authentication failure.
                return Ok(self.host_only_config(&error));
            }
        };
        // The idle stop must not end a child that this environment is still
        // spawning, dialing, or handshaking; the guard ends after install.
        let _establishing = plan.launch.as_ref().map(launcher::establishing);
        let sidecar = match connect_plan(&plan) {
            Ok(sidecar) => sidecar,
            Err(error) => match classify(error) {
                EstablishOutcome::ConfigDefect(error) => {
                    return Ok(self.host_only_config(&error));
                }
                EstablishOutcome::LaunchFailed(error) => {
                    // A launched process that never became ready fails the
                    // allocation: no environment handle exists to carry details.
                    return Err(EstablishFailure::Launch(error));
                }
                EstablishOutcome::Transport(error) => {
                    // A TLS handshake, trust, or hostname failure is an establish-time
                    // transport failure (ADR 0008 §5).
                    return Ok(self.host_only_state(
                        "08001",
                        format!("Cannot connect to the sidecar: {error}"),
                    ));
                }
            },
        };
        self.finish_establish(sidecar, plan, sql_dialect)
    }

    /// Store a configuration failure and return the host-only outcome.
    fn host_only_config(&self, error: &ConfigError) -> EnvReady {
        let failure = ConfigFailure {
            sql_state: error.sql_state(),
            message: error.to_string(),
        };
        *lock(&self.config_failure) = Some(failure.clone());
        EnvReady::HostOnly(failure)
    }

    /// Store a state failure and return the host-only outcome.
    fn host_only_state(&self, sql_state: &'static str, message: String) -> EnvReady {
        let failure = ConfigFailure { sql_state, message };
        *lock(&self.config_failure) = Some(failure.clone());
        EnvReady::HostOnly(failure)
    }

    /// Run the `hello` and `alloc_env` handshake and install the session.
    ///
    /// Any transport-level failure before the session exists leaves a host-only
    /// environment with `08001` stored for the connect entrypoints (ADR 0008 §5).
    /// A server-reported per-request failure leaves a host-only environment with
    /// `HY000`: the channel was intact, but no session was installed. An
    /// `alloc_env` rejection is an allocation error with no handle.
    fn finish_establish(
        &self,
        sidecar: Arc<Sidecar>,
        plan: GrpcClientPlan,
        sql_dialect: SqlDialect,
    ) -> Result<EnvReady, EstablishFailure> {
        match sidecar::run_handshake(&sidecar, 0, sidecar::env_handshake_deadline()) {
            Ok(next_request_id) => {
                *lock(&self.normalizer) = Arc::new(Normalizer::for_dialect(sql_dialect));
                self.install_sidecar(sidecar, plan, next_request_id);
                Ok(EnvReady::Connected)
            }
            Err(EstablishFailure::Transport(error)) => {
                sidecar.shutdown();
                Ok(self.host_only_state("08001", error.to_string()))
            }
            Err(EstablishFailure::Timeout(message)) => {
                sidecar.shutdown();
                Ok(self.host_only_state("08001", message))
            }
            Err(EstablishFailure::Server(message)) => {
                // The uninstalled transport is cleaned up; there is no environment
                // session to keep alive.
                sidecar.shutdown();
                Ok(self.host_only_state("HY000", message))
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

    /// Install a freshly established channel with the plan retained for reuse.
    pub fn install_sidecar(
        &self,
        sidecar: Arc<Sidecar>,
        plan: GrpcClientPlan,
        next_request_id: u64,
    ) {
        if let Some(launch) = plan.launch.as_ref() {
            launcher::register_channel(&launch.key, Arc::downgrade(&self.channel));
        }
        self.install_advertised_info_from(&sidecar);
        self.channel.install(sidecar, plan);
        self.next_request_id
            .store(next_request_id, Ordering::Relaxed);
    }

    /// Whether a channel is currently installed.
    pub fn has_sidecar(&self) -> bool {
        self.channel.sidecar().is_some()
    }

    /// The installed sidecar, if any.
    pub fn sidecar_handle(&self) -> Option<Arc<Sidecar>> {
        self.channel.sidecar()
    }

    /// Record a configuration discovery failure and its classified SQLSTATE.
    pub fn record_config_failure(&self, error: &ConfigError) {
        *lock(&self.config_failure) = Some(ConfigFailure {
            sql_state: error.sql_state(),
            message: error.to_string(),
        });
    }

    /// Record a configuration that loaded but cannot be used (`IM001`).
    pub fn record_config_state(&self, sql_state: &'static str, message: String) {
        *lock(&self.config_failure) = Some(ConfigFailure { sql_state, message });
    }

    /// The stored configuration failure, if discovery failed.
    pub fn config_failure(&self) -> Option<ConfigFailure> {
        lock(&self.config_failure).clone()
    }

    /// The connected sidecar's advertised capabilities, or the default (all
    /// false) when the environment is host-only or idle-closed.
    pub fn capabilities(&self) -> SidecarCapabilities {
        self.channel
            .sidecar()
            .map(|sidecar| sidecar.capabilities())
            .unwrap_or_default()
    }

    /// The sidecar's advertised auth capabilities, or neither bit when the
    /// environment is host-only or idle-closed.
    pub fn auth_capabilities(&self) -> AuthCapabilities {
        self.capabilities().auth()
    }

    /// Whether the sidecar opted out of host normalization
    /// (`HelloResponse.supports_raw_sql`). False when the environment is
    /// host-only or idle-closed.
    pub fn supports_raw_sql(&self) -> bool {
        self.capabilities().supports_raw_sql
    }

    /// The environment's default normalizer, built from the resolved driver
    /// key's `SqlDialect`.
    pub(crate) fn normalizer(&self) -> Arc<Normalizer> {
        Arc::clone(&lock(&self.normalizer))
    }

    /// The ODBC functions the connected sidecar advertised as unimplemented. A
    /// host-only or idle-closed environment has no channel and reports an
    /// empty list.
    pub fn unimplemented_functions(&self) -> Vec<String> {
        self.capabilities().unimplemented_names()
    }

    fn next_request_id(&self) -> u64 {
        self.next_request_id.fetch_add(1, Ordering::Relaxed)
    }

    /// The one absolute instant and report period an operation uses.
    ///
    /// Required behavior 6: an operation computes one instant at entry —
    /// `deadline`, or `now + TransportMaxCallMs` when it has none — and every
    /// later stage (slot wait, reopen wait, response wait, refresh/retry, and
    /// cancel acknowledgement) consumes it instead of recomputing a fresh
    /// backstop.
    fn call_deadline(&self, deadline: Option<Duration>) -> CallDeadline {
        match deadline {
            Some(duration) => CallDeadline {
                at: bounded_instant(duration),
                report: duration,
            },
            None => {
                let backstop = self.channel.backstop();
                CallDeadline {
                    at: bounded_instant(backstop),
                    report: backstop,
                }
            }
        }
    }

    /// Acquire the channel for one request under the operation's absolute
    /// deadline.
    ///
    /// An open channel reserves the request slot immediately. An idle-closed
    /// channel is reopened here with the retained plan, rerunning `hello` and
    /// `alloc_env` and re-allocating the server-side connection for every live
    /// (disconnected) DBC handle before the caller's request is sent. A
    /// terminal or host-only channel fails fast with `IpcError::Closed`. The
    /// wait for another caller's reopen is bounded by `deadline`.
    fn acquire(&self, deadline: Instant) -> Result<Active, IpcError> {
        match self.channel.begin_reopen_until(Some(deadline))? {
            Reopen::Acquired(sidecar) => Ok(self.channel.finish_acquired(sidecar)),
            Reopen::Closed => Err(IpcError::Closed),
            Reopen::Plan(plan) => self.reopen(&plan),
        }
    }

    /// Ensure the channel is open before a caller reads its capability bits or
    /// sends the first frame of an entrypoint, bounded by the operation's
    /// deadline.
    pub fn ensure_sidecar(&self, deadline: Option<Duration>) -> Result<(), IpcError> {
        let deadline = self.call_deadline(deadline);
        let _active = self.acquire(deadline.at)?;
        Ok(())
    }

    fn reopen(&self, plan: &GrpcClientPlan) -> Result<Active, IpcError> {
        // A relaunch is an establishment too: the idle stop defers until the
        // reopened channel is installed.
        let _establishing = plan.launch.as_ref().map(launcher::establishing);
        let deadline = sidecar::env_handshake_deadline();
        let start = self.next_request_id.load(Ordering::Relaxed);
        // Release the claim on every exit that does not install a channel,
        // including a panic, so later acquire calls can retry.
        let claim = ReopenClaim::claimed(&self.channel);
        let sidecar = match connect_plan(plan) {
            Ok(sidecar) => sidecar,
            Err(error) => match classify(error) {
                EstablishOutcome::ConfigDefect(error) => {
                    // A failed relaunch reports the decision-4 mapping: the spawn
                    // defect is stored so the connect entrypoint reports IM001
                    // from it, never the transport 08001.
                    self.record_config_failure(&error);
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
        match self.install_reopened_sidecar(sidecar, start, deadline) {
            Ok(active) => {
                claim.disarm();
                Ok(active)
            }
            Err(error) => Err(error),
        }
    }

    /// Handshake and restore connections on a candidate reopened sidecar, then
    /// install it and its validated advertisement. A failure shuts the
    /// candidate down and leaves the previous advertisement in place.
    fn install_reopened_sidecar(
        &self,
        sidecar: Arc<Sidecar>,
        start: u64,
        deadline: Duration,
    ) -> Result<Active, IpcError> {
        let result = sidecar::run_handshake(&sidecar, start, deadline).and_then(|next| {
            let next = self.restore_connections(&sidecar, next, deadline)?;
            Ok(next)
        });
        match result {
            Ok(next) => {
                self.next_request_id.store(next, Ordering::Relaxed);
                let supports = sidecar.capabilities().supports_get_info_advertisement;
                let values = sidecar.get_info_values();
                match self.channel.finish_reopen(sidecar) {
                    Some(active) => {
                        self.install_advertised_info_values(supports, &values);
                        Ok(active)
                    }
                    // A concurrent stop won the race; the new sidecar was shut
                    // down and no open channel is installed.
                    None => Err(IpcError::Closed),
                }
            }
            Err(error) => {
                sidecar.shutdown();
                Err(error.into_ipc())
            }
        }
    }

    /// Re-create the server-side connection for every allocated DBC on a
    /// reopened session and update its assigned id.
    ///
    /// At an idle close every connection is disconnected, so no statement or
    /// cursor state needs restoring. A failure abandons the reopen and leaves
    /// the environment reusable for a later retry.
    fn restore_connections(
        &self,
        sidecar: &Sidecar,
        mut next_request_id: u64,
        deadline: Duration,
    ) -> Result<u64, EstablishFailure> {
        let ids: Vec<usize> = lock(&self.connections).iter().copied().collect();
        for id in ids {
            let Some(dbc) = super::get_dbc(super::DbcId::from(id)) else {
                continue;
            };
            let request_id = next_request_id;
            next_request_id += 1;
            match sidecar.request(
                request_id,
                request::Body::AllocConnect(AllocConnectRequest {}),
                Some(deadline),
            ) {
                Ok(response::Body::Operation(operation))
                    if operation.connection_id != 0 && operation_succeeded(&operation) =>
                {
                    dbc.set_connection_id(WireConnId::from(operation.connection_id));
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
        Ok(next_request_id)
    }

    /// Send one request to this environment's sidecar under `deadline`.
    ///
    /// Use this for a body that carries no connection id (`hello`,
    /// `alloc_env`, `free_env`, `set_env_attr`, `alloc_connect`). A body that
    /// embeds [`Connection::connection_id`](Connection::connection_id) must be
    /// built with [`Environment::request_with_connection`] instead.
    ///
    /// The sidecar handle is cloned and the state lock released before the
    /// round trip; the sidecar's own round-trip slot preserves one data
    /// request at a time. `None` is bounded by the transport backstop.
    pub fn request(
        &self,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline(deadline);
        let active = self.acquire(deadline.at)?;
        let request_id = self.next_request_id();
        active.sidecar.request_until(request_id, body, deadline)
    }

    /// Send one request whose body embeds a connection id.
    ///
    /// The channel is acquired, and an idle-closed one reopened, before
    /// `build` reads [`Connection::connection_id`](Connection::connection_id).
    /// A reopen re-allocates every server-side connection, so a body carrying
    /// a connection id is built after acquire and can never carry a stale id.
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
    ///
    /// The channel is acquired, and an idle-closed one reopened, before
    /// `build` reads [`Connection::connection_id`](Connection::connection_id).
    /// `then` runs only for a reply and before the slot is released, so a
    /// caller that records state keeping the channel busy cannot race the idle
    /// thread.
    pub fn request_with_connection_then(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        then: impl FnOnce(&response::Body),
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline(deadline);
        let active = self.acquire(deadline.at)?;
        let body = build(dbc.connection_id().get());
        let request_id = self.next_request_id();
        let reply = active.sidecar.request_until(request_id, body, deadline);
        if let Ok(reply) = &reply {
            then(reply);
        }
        reply
    }

    /// Record a failed notification-only teardown on the surviving environment
    /// handle.
    ///
    /// The local handle is freed regardless; the failure means the sidecar may
    /// still hold the server-side cursor or connection, so the environment
    /// reports `08S01` and the detail goes to stderr.
    pub fn record_teardown_failure(&self, frame: &str, outcome: &NotifyOutcome) {
        if let NotifyOutcome::Failed(error) = outcome {
            record_teardown_error(&self.diags, frame, error);
        }
    }

    /// Send a teardown notification without reopening an idle-closed channel.
    ///
    /// The request slot is reserved before `build` reads
    /// [`Connection::connection_id`](Connection::connection_id), so a body that
    /// embeds a connection id observes the id of the open channel and never a
    /// stale one. A host-only or idle-closed environment has no session to
    /// notify (an idle-closed server session ended with its channel), so the
    /// call reports [`NotifyOutcome::Sent`] without invoking `build`: there is
    /// nothing to leak and no failure to record. A dead channel reports
    /// [`NotifyOutcome::Failed`]`(`[`IpcError::Closed`]`)`, because a transport
    /// failure or shutdown may have left a server-side object behind. A live
    /// channel whose write or reply fails reports [`NotifyOutcome::Failed`]
    /// too. A notice deferred while the slot is busy carries `frame` and a
    /// reporter that records a failed deferred write on this environment.
    pub fn notify(
        &self,
        frame: &'static str,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> NotifyOutcome {
        let deadline = self.call_deadline(deadline);
        let sidecar = match self.channel.reserve_notice() {
            Reservation::Acquired(sidecar) => sidecar,
            Reservation::NoSession => return NotifyOutcome::Sent,
            Reservation::Dead => return NotifyOutcome::Failed(IpcError::Closed),
        };
        let active = self.channel.finish_acquired(sidecar);
        let body = build(dbc.connection_id().get());
        let request_id = self.next_request_id();
        let diags = self.diags.clone();
        let report: TeardownFailureReporter = Box::new(move |frame: &str, error: &IpcError| {
            record_teardown_diagnostic(&diags, frame, error);
        });
        active
            .sidecar
            .notify(request_id, body, Some(deadline.at), frame, report)
    }

    /// Send one data request, refreshing and retrying once on a `28000` when
    /// the connection and the sidecar both support it (ADR 0009 decision 6).
    ///
    /// The channel is acquired, and an idle-closed one reopened, before `build`
    /// reads [`Connection::connection_id`](Connection::connection_id) and
    /// before the refresh context is captured. A reopen re-allocates every
    /// server-side connection, so building the body after acquire means it can
    /// never carry a stale id. A non-OAuth2 connection or a sidecar without the
    /// capability sees the reply unchanged.
    pub fn request_with_refresh(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline(deadline);
        let active = self.acquire(deadline.at)?;
        let connection_id = dbc.connection_id().get();
        let refresh = dbc.refresh_context();
        let sidecar = &active.sidecar;
        let send = |body: request::Body, internal: bool| {
            let request_id = self.next_request_id();
            if internal {
                sidecar.request_internal(request_id, body, deadline, connection_id)
            } else {
                sidecar.request_until(request_id, body, deadline)
            }
        };
        let (result, _cloned) = crate::odbc::auth::RetryPolicy::run(
            connection_id,
            refresh.as_deref(),
            sidecar.capabilities().supports_auth_refresh,
            build(connection_id),
            send,
            || sidecar.shutdown(),
        );
        result
    }

    /// Send a cancel frame for the in-flight request `build` names.
    ///
    /// This does not take the sidecar's round-trip slot: cancellation is
    /// out-of-band control (ADR 0002 decision 4). The request slot is reserved
    /// before `build` reads a connection id, so it observes the id of the open
    /// channel. With no open channel nothing can be in flight and no reopen is
    /// attempted, so the outcome is [`CancelOutcome::NoOperation`].
    pub fn cancel(&self, build: impl FnOnce() -> CancelTarget) -> CancelOutcome {
        let Some(sidecar) = self.channel.reserve() else {
            return CancelOutcome::NoOperation;
        };
        let active = self.channel.finish_acquired(sidecar);
        let request_id = self.next_request_id();
        active.sidecar.cancel(request_id, build())
    }

    /// Record that a connection opened.
    pub fn connection_connected(&self) {
        self.channel.connection_connected();
    }

    /// Record that a connection is no longer open.
    pub fn connection_disconnected(&self) {
        self.channel.connection_disconnected();
    }

    /// Terminate the channel, if present. Idempotent.
    ///
    /// The idle thread is stopped and joined before the installed sidecar is
    /// taken; an idle-closed channel simply has no sidecar to terminate.
    pub fn shutdown(&self) {
        if let Some(sidecar) = self.channel.stop_and_take() {
            sidecar.shutdown();
        }
    }

    /// `SQLFreeHandle(ENV)`: stop the idle thread, then send `free_env` to an
    /// open channel and close it.
    ///
    /// An idle-closed channel sends nothing; its server session ended with the
    /// channel. The launched child is not stopped here: its lifetime is the
    /// idle rule, so freeing and reallocating environments does not pay a
    /// process start each cycle.
    pub fn dissolve(&self, deadline: Duration) {
        self.release_launcher();
        let Some(sidecar) = self.channel.stop_and_take() else {
            return;
        };
        let request_id = self.next_request_id();
        drop(sidecar.request(
            request_id,
            request::Body::FreeEnv(FreeEnvRequest {}),
            Some(deadline),
        ));
        sidecar.shutdown();
    }

    /// Release the launcher entry once, on free or drop.
    fn release_launcher(&self) {
        if self.launcher_released.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(key) = self.channel.launch_key() {
            launcher::release(&key);
        }
    }

    /// `SQLEndTran` for an environment scope.
    ///
    /// The host keeps no active transaction on any connection, so a valid
    /// `CompletionType` is a host-local no-op that succeeds, whether the
    /// environment has no connections, unconnected ones, connected ones, or a
    /// stored configuration failure. An invalid completion type is `HY012` on
    /// this environment.
    pub fn end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        if completion_type != SQL_COMMIT && completion_type != SQL_ROLLBACK {
            self.diags.set(
                SqlState::InvalidTransactionOperationCode,
                0,
                format!("Invalid transaction operation code {completion_type}"),
            );
            return SQL_ERROR;
        }
        self.diags.clear();
        SQL_SUCCESS
    }
}

impl Drop for Environment {
    /// A dropped environment joins its idle timer and closes an open channel,
    /// even when `SQLFreeHandle(ENV)` was never reached (a host-only or failed
    /// allocation has no timer and nothing to close). The launcher entry is
    /// released so the child's idle rule starts even without an explicit free.
    fn drop(&mut self) {
        self.release_launcher();
        self.shutdown();
    }
}

/// Connect (and in launch mode spawn or relaunch) the sidecar a plan names.
pub(crate) fn connect_plan(plan: &GrpcClientPlan) -> Result<Arc<Sidecar>, SidecarError> {
    if plan.launch.is_some() {
        launcher::acquire(plan)
    } else {
        Sidecar::connect_grpc(plan).map(Arc::new)
    }
}

/// Releases an idle-reopen claim on every exit that does not install a channel.
///
/// `Channel::reopen_failed` is idempotent: it clears the claim and wakes the
/// callers waiting on it, so it is safe after an explicit failure path too.
struct ReopenClaim<'a> {
    channel: &'a Channel,
    installed: bool,
}

impl<'a> ReopenClaim<'a> {
    fn claimed(channel: &'a Channel) -> Self {
        Self {
            channel,
            installed: false,
        }
    }

    /// Mark the channel installed so the claim is left in place.
    fn disarm(mut self) {
        self.installed = true;
    }
}

impl Drop for ReopenClaim<'_> {
    fn drop(&mut self) {
        if !self.installed {
            self.channel.reopen_failed();
        }
    }
}

/// Whether the reply is a successful outcome, an `UNSPECIFIED` status falling
/// back to its `success` bit.
fn operation_succeeded(operation: &flex_odbc_proto::OperationResponse) -> bool {
    match flex_odbc_proto::OperationStatus::try_from(operation.status) {
        Ok(
            flex_odbc_proto::OperationStatus::Success
            | flex_odbc_proto::OperationStatus::SuccessWithInfo,
        ) => true,
        Ok(flex_odbc_proto::OperationStatus::NoData | flex_odbc_proto::OperationStatus::Error) => {
            false
        }
        Ok(flex_odbc_proto::OperationStatus::Unspecified) | Err(_) => operation.success,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response, get_info_value};

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::odbc::convert::types::{
        SQL_BIT, SQL_DATE, SQL_DOUBLE, SQL_INTEGER, SQL_TIME, SQL_TIMESTAMP, SQL_TYPE_DATE,
        SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_WVARCHAR,
    };
    use crate::odbc::handles;
    use crate::odbc::{SQL_GROUP_BY, SQL_HANDLE_DBC, SQL_HANDLE_ENV};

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

        env.channel.mark_idle_closed();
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
        let dbc = Connection::new(crate::odbc::handles::EnvId::from(1), WireConnId::new(0));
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
            env.channel.stop_and_take().is_none(),
            "a host-only channel has no sidecar to take"
        );
        let dbc = Connection::new(crate::odbc::handles::EnvId::from(1), WireConnId::new(0));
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

        env.channel.mark_idle_closed();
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
        env.channel.mark_idle_closed();
    }

    #[test]
    fn reopen_replaces_the_advertised_map() {
        let env = Environment::new();
        env.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 1)]);
        env.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::Success,
        );
        let result = env.install_reopened_sidecar(sidecar, 0, Duration::from_millis(100));
        assert!(result.is_ok(), "the reopen installs the new channel");
        drop(result);
        responder.join().expect("responder");

        assert_eq!(
            env.advertised_info(SQL_GROUP_BY),
            Some(InfoValue::SmallInt(2))
        );
        env.channel.mark_idle_closed();
    }

    #[test]
    fn failed_reopen_handshake_keeps_the_previous_advertised_map() {
        let env = Environment::new();
        env.install_advertised_info_values(true, &[advertised_number(SQL_GROUP_BY, 1)]);
        env.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::HelloTransportError,
        );
        let result = env.install_reopened_sidecar(sidecar, 0, Duration::from_millis(100));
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
        env.channel.mark_idle_closed();

        let (sidecar, requests) = test_sidecar();
        let responder = spawn_handshake_responder(
            Arc::clone(&sidecar),
            requests,
            vec![advertised_number(SQL_GROUP_BY, 2)],
            HandshakeOutcome::RestoreConnectFailure,
        );
        let result = env.install_reopened_sidecar(sidecar, 0, Duration::from_millis(100));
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
        let outcome = env.finish_establish(sidecar, plan(), SqlDialect::Tsql);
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
}
