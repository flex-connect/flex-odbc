//! Database and schema enumeration for the setup dialog (ADR 0019).
//!
//! The service runs one transient host-internal environment -> sidecar ->
//! connection -> connect -> `enumerate` frame -> free cycle. It reuses the
//! setup dialog Test lifecycle ([`crate::odbc::connect`]) and never touches a
//! handle registry entry, an export, or a user-visible handle. Every path frees
//! the connection (when one was allocated) before the environment so the
//! sidecar is reaped.
//!
//! The sidecar's `HelloResponse.supports_enumeration` bit is the capability
//! gate: without it no connection request and no `EnumerateRequest` are sent.
//! All failures are informational; the caller keeps the dialog usable.

use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use flex_odbc_proto::{
    EnumerateRequest as WireEnumerateRequest, EnumerateScope as WireScope, request, response,
};

use crate::config::DriverConfig;
use crate::error::{ConfigError, IpcError, SidecarError};
use crate::odbc::connect;
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::{self, Environment};
use crate::odbc::{SQL_SUCCESS, SQL_SUCCESS_WITH_INFO};
use crate::platform;
use crate::setup_engine::dsn;
use crate::sidecar::{self, EstablishFailure};

/// The host's default cap when the caller passes `max_items == 0`.
pub const DEFAULT_MAX_ITEMS: u32 = 1_024;

/// The default upper bound on one probe.
pub const DEFAULT_ENUMERATE_TIMEOUT: Duration = Duration::from_secs(10);

/// One budget shared by every stage of a probe.
///
/// The caller's [`EnumerateLimits::deadline`] bounds the whole cycle, so each
/// stage is handed whatever remains rather than the full limit. A stage that
/// starts with no remainder reports the probe timeout directly, without a
/// request.
#[derive(Clone, Copy)]
struct ProbeBudget {
    started: Instant,
    limit: Duration,
}

impl ProbeBudget {
    fn new(limit: Duration) -> Self {
        Self {
            started: Instant::now(),
            limit,
        }
    }

    /// The time left in the budget, or `None` once it is spent.
    fn remaining(&self) -> Option<Duration> {
        let left = self.limit.saturating_sub(self.started.elapsed());
        (!left.is_zero()).then_some(left)
    }
}

/// The list a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumerateScope {
    Databases,
    Schemas,
}

/// The request bounds: `max_items == 0` means [`DEFAULT_MAX_ITEMS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnumerateLimits {
    pub max_items: u32,
    /// Bounds the whole probe, independent of any ODBC timeout attribute.
    pub deadline: Duration,
}

impl Default for EnumerateLimits {
    fn default() -> Self {
        Self {
            max_items: 0,
            deadline: DEFAULT_ENUMERATE_TIMEOUT,
        }
    }
}

/// The result of one probe. Never carries a dial value or a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerateOutcome {
    /// The sidecar did not advertise the capability, or the scope is not
    /// supported. Never an error.
    Unsupported,
    Enumerated {
        names: Vec<String>,
        truncated: bool,
    },
    /// A live attempt failed. Informational; never blocks setup.
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

/// Run one enumeration probe against the sidecar `driver_config` names.
///
/// The connection string is rendered from `values` exactly as given, in key
/// order and with the canonical quoting rule; secrets are included because the
/// probe never persists the string. Nothing here logs a value.
pub fn enumerate(
    driver_config: &DriverConfig,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
) -> EnumerateOutcome {
    enumerate_resolved(Ok(driver_config), values, scope, limits)
}

/// The service body behind [`enumerate`], parameterized over config resolution
/// so the discovery-failure mapping is testable without a registry key.
fn enumerate_resolved(
    driver_config: Result<&DriverConfig, ConfigError>,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
) -> EnumerateOutcome {
    // The one budget that bounds the whole probe.
    let budget = ProbeBudget::new(limits.deadline);
    let driver_config = match driver_config {
        Ok(config) => config,
        Err(error) => return failure(error.sql_state(), error.to_string()),
    };
    // A resolved config can still be unusable (TLS material, token, or endpoint
    // defects). The plan is built before any environment exists, so a defect
    // allocates no sidecar, exactly like the connect path's stored `IM001`.
    let base = platform::current_module_dir().unwrap_or_default();
    let plan = match driver_config.grpc_client_plan(&base) {
        Ok(plan) => plan,
        Err(error) => return failure(error.sql_state(), error.to_string()),
    };

    let env_id = handles::alloc_env();
    let Some(env) = handles::get_env(env_id) else {
        return state_failure(
            Some("HY000"),
            "could not allocate the enumeration environment",
        );
    };
    if let Err(outcome) = establish(&env, plan, budget) {
        connect::free_test_environment(env_id);
        return outcome;
    }
    run_probe(env_id, &env, values, scope, limits, budget)
}

/// Connect the sidecar from the resolved plan and run the handshake, bounded by
/// the probe's shared budget.
fn establish(
    env: &Environment,
    plan: crate::transport::GrpcClientPlan,
    budget: ProbeBudget,
) -> Result<(), EnumerateOutcome> {
    if budget.remaining().is_none() {
        return Err(probe_timeout("the probe timed out before the handshake"));
    }
    // The shared launch-aware connect spawns or relaunches a host-launched
    // sidecar, so enumeration dials the child's chosen port instead of the
    // plan's placeholder.
    let sidecar = match handles::connect_plan(&plan) {
        Ok(sidecar) => sidecar,
        Err(SidecarError::Config(error)) => {
            return Err(failure(error.sql_state(), error.to_string()));
        }
        Err(SidecarError::Launch(message)) => {
            return Err(state_failure(
                "08001",
                format!("Cannot start the sidecar: {message}"),
            ));
        }
        Err(error) => {
            return Err(state_failure(
                "08001",
                format!("Cannot connect to the sidecar: {error}"),
            ));
        }
    };
    let Some(handshake_deadline) = budget.remaining() else {
        sidecar.shutdown();
        return Err(probe_timeout("the probe timed out before the handshake"));
    };
    match sidecar::run_handshake(&sidecar, 0, handshake_deadline) {
        Ok(next_request_id) => {
            env.install_sidecar(sidecar, plan, next_request_id);
            Ok(())
        }
        Err(EstablishFailure::Timeout(message)) => {
            sidecar.shutdown();
            Err(probe_timeout(format!("the handshake timed out: {message}")))
        }
        Err(EstablishFailure::Transport(message) | EstablishFailure::Rejected(message)) => {
            sidecar.shutdown();
            Err(state_failure("08001", message))
        }
        Err(EstablishFailure::Server(message)) => {
            sidecar.shutdown();
            Err(state_failure("HY000", message))
        }
    }
}

/// Check the capability, allocate one connection, probe it, then free both.
fn run_probe(
    env_id: usize,
    env: &Environment,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
    budget: ProbeBudget,
) -> EnumerateOutcome {
    let advertised = env
        .sidecar_handle()
        .is_some_and(|sidecar| sidecar.supports_enumeration());
    if !advertised {
        connect::free_test_environment(env_id);
        return EnumerateOutcome::Unsupported;
    }

    let Some(remaining) = budget.remaining() else {
        connect::free_test_environment(env_id);
        return probe_timeout("the probe timed out before alloc_connect");
    };
    let dbc_id = match connect::alloc_connect_with_deadline(env_id, env, Some(remaining)) {
        Ok((dbc_id, _)) => dbc_id,
        Err(_) => {
            let outcome = if budget.remaining().is_none() {
                probe_timeout("the probe timed out during alloc_connect")
            } else {
                outcome_from_diagnostics(&env.diags)
            };
            connect::free_test_environment(env_id);
            return outcome;
        }
    };
    let outcome = probe_connection(env, dbc_id, values, scope, limits, budget);
    connect::free_test_connection(dbc_id, env_id);
    outcome
}

/// Connect with the rendered values and send one `EnumerateRequest`, each under
/// the remaining probe budget.
fn probe_connection(
    env: &Environment,
    dbc_id: usize,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
    budget: ProbeBudget,
) -> EnumerateOutcome {
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return state_failure(Some("08001"), "the enumeration connection is not available");
    };
    let connection_string = render_values(values);
    let Some(connect_deadline) = budget.remaining() else {
        return probe_timeout("the probe timed out before connect");
    };
    let return_code =
        connect::connect_with_string(&dbc, &connection_string, Some(connect_deadline));
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return outcome_from_diagnostics(&dbc.diags);
    }

    let Some(enumerate_deadline) = budget.remaining() else {
        return probe_timeout("the probe timed out before the enumerate request");
    };
    let reply = env.request_with_connection(
        &dbc,
        |connection_id| {
            request::Body::Enumerate(WireEnumerateRequest {
                connection_id,
                scope: wire_scope(scope),
                max_items: limits.max_items,
            })
        },
        Some(enumerate_deadline),
    );
    match reply {
        Ok(response::Body::Enumerate(reply)) => reply_outcome(reply, limits.max_items),
        Ok(_) => unexpected_reply(),
        Err(error) => transport_outcome(env, &error),
    }
}

/// Render the dialog's current values as a connection string with the
/// canonical quoting rule. No value is dropped, substituted, or rewritten.
fn render_values(values: &BTreeMap<String, String>) -> String {
    let mut connection_string = String::new();
    for (key, value) in values {
        connection_string.push_str(key);
        connection_string.push('=');
        connection_string.push_str(&dsn::quote_value(value));
        connection_string.push(';');
    }
    connection_string
}

fn wire_scope(scope: EnumerateScope) -> i32 {
    match scope {
        EnumerateScope::Databases => WireScope::Databases as i32,
        EnumerateScope::Schemas => WireScope::Schemas as i32,
    }
}

/// Map a well-formed `EnumerateResponse`.
fn reply_outcome(reply: flex_odbc_proto::EnumerateResponse, max_items: u32) -> EnumerateOutcome {
    if !reply.supported {
        return EnumerateOutcome::Unsupported;
    }
    if !reply.success {
        if reply.sql_state.is_empty() {
            return unexpected_reply();
        }
        return failure(reply.sql_state, reply.error_message);
    }
    if !reply.sql_state.is_empty() {
        return unexpected_reply();
    }

    let limit = effective_max_items(max_items);
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let mut dropped = false;
    for name in reply.names {
        if !seen.insert(name.clone()) {
            continue;
        }
        if names.len() >= limit {
            dropped = true;
        } else {
            names.push(name);
        }
    }
    EnumerateOutcome::Enumerated {
        names,
        truncated: reply.truncated || dropped,
    }
}

fn effective_max_items(max_items: u32) -> usize {
    if max_items == 0 {
        DEFAULT_MAX_ITEMS as usize
    } else {
        max_items as usize
    }
}

/// A transport, protocol, or malformed-frame failure before an envelope reply.
fn transport_outcome(env: &Environment, error: &IpcError) -> EnumerateOutcome {
    if matches!(error, IpcError::Timeout { .. }) {
        return state_failure(
            "HYT00",
            format!("The enumeration request timed out: {error}"),
        );
    }
    if !error.transport_applied_fate() {
        env.shutdown();
    }
    state_failure("08S01", format!("Sidecar communication failed: {error}"))
}

fn outcome_from_diagnostics(diags: &DiagSink) -> EnumerateOutcome {
    match diags.records().into_iter().next() {
        Some(record) => {
            let state = record.state_str().to_owned();
            failure(state, record.message)
        }
        None => state_failure(None, "the enumeration connection failed"),
    }
}

fn unexpected_reply() -> EnumerateOutcome {
    state_failure(
        "HY000",
        "The sidecar returned an unexpected response to enumerate",
    )
}

fn failure(sql_state: impl Into<String>, message: impl Into<String>) -> EnumerateOutcome {
    EnumerateOutcome::Failed {
        sql_state: Some(sql_state.into()),
        message: message.into(),
    }
}

/// A failure that may carry no SQLSTATE (a local allocation defect).
fn state_failure(
    sql_state: impl Into<Option<&'static str>>,
    message: impl Into<String>,
) -> EnumerateOutcome {
    EnumerateOutcome::Failed {
        sql_state: sql_state.into().map(str::to_owned),
        message: message.into(),
    }
}

/// A probe stage exhausted the caller's shared budget.
fn probe_timeout(message: impl Into<String>) -> EnumerateOutcome {
    state_failure("HYT00", message)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{EnumerateResponse, HelloResponse, OperationResponse, Request, Response};

    use super::*;
    use crate::config::GrpcAuthKeys;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::ipc::trust_roots::TrustRootsGuard;
    use crate::test_certs::TlsIdentity;

    /// What the scripted sidecar answers to `enumerate`.
    #[derive(Clone)]
    enum Script {
        Reply(EnumerateResponse),
        WrongVariant,
        EmptyBody,
        FrameError,
        Hang(Duration),
    }

    #[derive(Clone, Copy)]
    enum ConnectReply {
        Success,
        Failure {
            sql_state: &'static str,
            message: &'static str,
        },
        /// Accept the frame, then stall before answering it.
        Hang(Duration),
    }

    struct State {
        supports_enumeration: bool,
        connect: ConnectReply,
        script: Script,
        frames: Vec<&'static str>,
        hello_enumeration: Vec<bool>,
        connection_strings: Vec<String>,
        enumerations: Vec<(u64, i32, u32)>,
    }

    struct Scripted {
        state: Arc<Mutex<State>>,
    }

    fn operation(success: bool, connection_id: u64) -> OperationResponse {
        OperationResponse {
            success,
            connection_id,
            ..Default::default()
        }
    }

    #[async_trait]
    impl SidecarService for Scripted {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let (body, hang) = {
                let mut state = self.state.lock().expect("state");
                match request.body {
                    Some(request::Body::Hello(hello)) => {
                        state.frames.push("hello");
                        state.hello_enumeration.push(hello.supports_enumeration);
                        let reply = HelloResponse {
                            version: PROTOCOL_VERSION,
                            implementation: "enumerate-test".to_owned(),
                            supports_enumeration: state.supports_enumeration,
                            ..Default::default()
                        };
                        (Some(response::Body::Hello(reply)), None)
                    }
                    Some(request::Body::AllocEnv(_)) => {
                        state.frames.push("alloc_env");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::AllocConnect(_)) => {
                        state.frames.push("alloc_connect");
                        (Some(response::Body::Operation(operation(true, 7))), None)
                    }
                    Some(request::Body::Connect(connect)) => {
                        state.frames.push("connect");
                        state
                            .connection_strings
                            .push(connect.connection_string.clone());
                        match state.connect {
                            ConnectReply::Success => (
                                Some(response::Body::Operation(operation(
                                    true,
                                    connect.connection_id,
                                ))),
                                None,
                            ),
                            ConnectReply::Failure { sql_state, message } => (
                                Some(response::Body::Operation(OperationResponse {
                                    success: false,
                                    sql_state: sql_state.to_owned(),
                                    error_message: message.to_owned(),
                                    ..Default::default()
                                })),
                                None,
                            ),
                            ConnectReply::Hang(duration) => (
                                Some(response::Body::Operation(operation(
                                    true,
                                    connect.connection_id,
                                ))),
                                Some(duration),
                            ),
                        }
                    }
                    Some(request::Body::Enumerate(enumerate)) => {
                        state.frames.push("enumerate");
                        state.enumerations.push((
                            enumerate.connection_id,
                            enumerate.scope,
                            enumerate.max_items,
                        ));
                        match state.script.clone() {
                            Script::Reply(reply) => (Some(response::Body::Enumerate(reply)), None),
                            Script::WrongVariant => {
                                (Some(response::Body::Operation(operation(true, 0))), None)
                            }
                            Script::EmptyBody => (None, None),
                            Script::FrameError => {
                                return Err(Status::internal("frame error"));
                            }
                            Script::Hang(duration) => (
                                Some(response::Body::Enumerate(EnumerateResponse {
                                    supported: true,
                                    success: true,
                                    ..Default::default()
                                })),
                                Some(duration),
                            ),
                        }
                    }
                    Some(request::Body::Disconnect(_)) => {
                        state.frames.push("disconnect");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::FreeConnect(_)) => {
                        state.frames.push("free_connect");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::FreeEnv(_)) => {
                        state.frames.push("free_env");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    _ => (Some(response::Body::Operation(operation(true, 0))), None),
                }
            };
            if let Some(duration) = hang {
                std::thread::sleep(duration);
            }
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body,
            }))
        }
    }

    struct Fixture {
        config: DriverConfig,
        state: Arc<Mutex<State>>,
        _server: TestServer,
        _roots: TrustRootsGuard,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new(supports_enumeration: bool, connect: ConnectReply, script: Script) -> Self {
            let identity = TlsIdentity::generate();
            let state = Arc::new(Mutex::new(State {
                supports_enumeration,
                connect,
                script,
                frames: Vec::new(),
                hello_enumeration: Vec::new(),
                connection_strings: Vec::new(),
                enumerations: Vec::new(),
            }));
            let server = TestServer::start_tls(
                Scripted {
                    state: Arc::clone(&state),
                },
                &identity,
                false,
            );
            let dir = tempfile::tempdir().expect("tempdir");
            let token = dir.path().join("token");
            std::fs::write(&token, b"enum-token\n").expect("write the token");
            let config = DriverConfig::test_grpc(
                server.endpoint(),
                GrpcAuthKeys {
                    server_name: Some("localhost".to_owned()),
                    token_file: Some(token),
                    ..Default::default()
                },
            );
            let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                .expect("install the test trust roots");
            Self {
                config,
                state,
                _server: server,
                _roots: roots,
                _dir: dir,
            }
        }

        fn frames(&self) -> Vec<&'static str> {
            self.state.lock().expect("state").frames.clone()
        }

        fn count(&self, frame: &str) -> usize {
            self.frames()
                .into_iter()
                .filter(|candidate| *candidate == frame)
                .count()
        }

        fn hello_enumeration(&self) -> Vec<bool> {
            self.state.lock().expect("state").hello_enumeration.clone()
        }

        fn enumerations(&self) -> Vec<(u64, i32, u32)> {
            self.state.lock().expect("state").enumerations.clone()
        }

        fn connection_strings(&self) -> Vec<String> {
            self.state.lock().expect("state").connection_strings.clone()
        }
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn success_names(names: &[&str]) -> Script {
        Script::Reply(EnumerateResponse {
            supported: true,
            success: true,
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            ..Default::default()
        })
    }

    fn sql_state(outcome: &EnumerateOutcome) -> Option<&str> {
        match outcome {
            EnumerateOutcome::Failed { sql_state, .. } => sql_state.as_deref(),
            _ => None,
        }
    }

    #[test]
    fn capability_absent_is_unsupported_without_a_request() {
        let fixture = Fixture::new(false, ConnectReply::Success, success_names(&["Sales"]));
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(outcome, EnumerateOutcome::Unsupported);
        assert_eq!(fixture.hello_enumeration(), vec![true]);
        assert_eq!(fixture.count("hello"), 1);
        assert_eq!(fixture.count("alloc_env"), 1);
        assert_eq!(fixture.count("alloc_connect"), 0);
        assert_eq!(fixture.count("connect"), 0);
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn databases_scope_returns_names_in_sidecar_order() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["Sales", "Warehouse"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
                truncated: false,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 0)]
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn schemas_scope_returns_names() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["dbo", "audit"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Schemas,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["dbo".to_owned(), "audit".to_owned()],
                truncated: false,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Schemas as i32, 0)]
        );
    }

    #[test]
    fn per_scope_unsupported_maps_to_unsupported() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: false,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(outcome, EnumerateOutcome::Unsupported);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn truncated_reply_reports_truncated() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: true,
                names: vec!["Sales".to_owned()],
                truncated: true,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned()],
                truncated: true,
            }
        );
    }

    #[test]
    fn max_items_zero_applies_the_host_default() {
        let many: Vec<String> = (0..(DEFAULT_MAX_ITEMS + 1))
            .map(|index| format!("db{index}"))
            .collect();
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: true,
                names: many,
                truncated: false,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                max_items: 0,
                ..EnumerateLimits::default()
            },
        );

        match outcome {
            EnumerateOutcome::Enumerated { names, truncated } => {
                assert_eq!(names.len(), DEFAULT_MAX_ITEMS as usize);
                assert!(truncated, "the cap dropped names");
            }
            other => panic!("expected Enumerated, got {other:?}"),
        }
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 0)]
        );
    }

    #[test]
    fn max_items_caps_forwarded_and_returned_names() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["a", "b", "c", "d"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                max_items: 2,
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["a".to_owned(), "b".to_owned()],
                truncated: true,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 2)]
        );
    }

    #[test]
    fn duplicate_names_keep_the_first_occurrence() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["beta", "alpha", "beta", "gamma"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["beta".to_owned(), "alpha".to_owned(), "gamma".to_owned()],
                truncated: false,
            }
        );
    }

    #[test]
    fn discovery_failure_maps_im002() {
        let outcome = enumerate_resolved(
            Err(ConfigError::NotFound {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
            }),
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("IM002"));
    }

    #[test]
    fn unusable_configuration_maps_im001() {
        // A loopback endpoint with no client certificate and no token cannot be
        // used; the plan build is the connect path's stored `IM001`.
        let config = DriverConfig::test_grpc("https://127.0.0.1:1", GrpcAuthKeys::default());
        let outcome = enumerate(
            &config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("IM001"));
    }

    #[test]
    fn channel_failure_maps_08001() {
        let dir = tempfile::tempdir().expect("tempdir");
        let token = dir.path().join("token");
        std::fs::write(&token, b"enum-token\n").expect("write the token");
        // A valid plan pointing at a closed loopback port: the channel cannot
        // be established.
        let config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            GrpcAuthKeys {
                server_name: Some("localhost".to_owned()),
                token_file: Some(token),
                ..Default::default()
            },
        );
        let outcome = enumerate(
            &config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08001"));
    }

    #[test]
    fn transport_failure_maps_08s01() {
        let fixture = Fixture::new(true, ConnectReply::Success, Script::FrameError);
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08S01"));
    }

    #[test]
    fn connect_failure_maps_the_connect_sqlstate() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Failure {
                sql_state: "28000",
                message: "Login failed",
            },
            success_names(&["Sales"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Failed {
                sql_state: Some("28000".to_owned()),
                message: "Login failed".to_owned(),
            }
        );
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn reply_failure_maps_the_reply_sqlstate() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: false,
                sql_state: "08004".to_owned(),
                error_message: "session limit".to_owned(),
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Failed {
                sql_state: Some("08004".to_owned()),
                message: "session limit".to_owned(),
            }
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn malformed_reply_maps_08s01() {
        let fixture = Fixture::new(true, ConnectReply::Success, Script::EmptyBody);
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08S01"));
    }

    #[test]
    fn unexpected_reply_maps_hy000() {
        // A well-formed reply with a different response variant.
        {
            let fixture = Fixture::new(true, ConnectReply::Success, Script::WrongVariant);
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
        // Contradictory: failure without a SQLSTATE.
        {
            let fixture = Fixture::new(
                true,
                ConnectReply::Success,
                Script::Reply(EnumerateResponse {
                    supported: true,
                    success: false,
                    ..Default::default()
                }),
            );
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
        // Contradictory: success carrying a SQLSTATE.
        {
            let fixture = Fixture::new(
                true,
                ConnectReply::Success,
                Script::Reply(EnumerateResponse {
                    supported: true,
                    success: true,
                    sql_state: "01000".to_owned(),
                    ..Default::default()
                }),
            );
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
    }

    #[test]
    fn deadline_maps_hyt00() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Hang(Duration::from_millis(500)),
        );
        let started = std::time::Instant::now();
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                deadline: Duration::from_millis(50),
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(sql_state(&outcome), Some("HYT00"));
        assert!(
            started.elapsed() < WAIT,
            "the probe outlived its deadline: {:?}",
            started.elapsed()
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn probe_deadline_bounds_a_hung_connect_frame() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Hang(Duration::from_millis(500)),
            success_names(&["Sales"]),
        );
        let started = std::time::Instant::now();
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                deadline: Duration::from_millis(50),
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(sql_state(&outcome), Some("HYT00"));
        assert!(
            started.elapsed() < WAIT,
            "the probe outlived its deadline: {:?}",
            started.elapsed()
        );
        assert_eq!(fixture.count("connect"), 1);
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn values_are_forwarded_unchanged() {
        let fixture = Fixture::new(true, ConnectReply::Success, success_names(&["Sales"]));
        let values = values(&[("PWD", "p@ss;word"), ("Server", "db host"), ("UID", "user")]);
        let outcome = enumerate(
            &fixture.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert!(matches!(outcome, EnumerateOutcome::Enumerated { .. }));
        assert_eq!(
            fixture.connection_strings(),
            vec!["PWD={p@ss;word};Server=db host;UID=user;".to_owned()]
        );
    }

    #[test]
    fn outcome_and_status_contain_no_value_or_secret() {
        let fixture = Fixture::new(true, ConnectReply::Success, success_names(&["Sales"]));
        let values = values(&[("PWD", "hunter2"), ("Server", "db")]);
        let outcome = enumerate(
            &fixture.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );
        let rendered = format!("{outcome:?}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(!rendered.contains("enum-token"), "{rendered}");

        let failing = Fixture::new(
            true,
            ConnectReply::Failure {
                sql_state: "28000",
                message: "Login failed",
            },
            success_names(&["Sales"]),
        );
        let outcome = enumerate(
            &failing.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );
        let rendered = format!("{outcome:?}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(!rendered.contains("enum-token"), "{rendered}");
    }
}
