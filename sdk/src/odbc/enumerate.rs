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
use std::sync::Arc;
use std::time::{Duration, Instant};

use flex_odbc_proto::{
    EnumerateRequest as WireEnumerateRequest, EnumerateScope as WireScope, request, response,
};

use crate::config::{DriverConfig, RegistryLocation};
use crate::error::{ConfigError, IpcError, SidecarError};
use crate::launcher;
use crate::odbc::connect;
use crate::odbc::diag::{DiagSink, sidecar_communication_message};
use crate::odbc::handles::{self, Connection, EnvId, Environment};
use crate::odbc::{SQL_SUCCESS, SQL_SUCCESS_WITH_INFO};
use crate::platform;
use crate::setup_engine::enumerate::{
    DEFAULT_MAX_ITEMS, EnumerateLimits, EnumerateOutcome, EnumerateScope,
};
use crate::sidecar::{self, EstablishFailure};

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

/// Run one enumeration probe bound to the named driver key, so the transient
/// connection resolves the same key whose configuration the probe loaded.
pub(crate) fn enumerate_for_driver(
    driver: &str,
    driver_config: &DriverConfig,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
) -> EnumerateOutcome {
    enumerate_with_driver(Ok(driver_config), driver, values, scope, limits)
}

/// The service body behind [`enumerate`], parameterized over config resolution
/// so the discovery-failure mapping is testable without a registry key.
pub(crate) fn enumerate_resolved(
    driver_config: Result<&DriverConfig, ConfigError>,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
) -> EnumerateOutcome {
    enumerate_with_driver(driver_config, "", values, scope, limits)
}

fn enumerate_with_driver(
    driver_config: Result<&DriverConfig, ConfigError>,
    driver: &str,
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

    let (env_id, env) = handles::alloc_env_object();
    let location = RegistryLocation::for_connection((!driver.trim().is_empty()).then_some(driver));
    if let Err(outcome) = establish(&env, driver_config, &location, plan, budget) {
        connect::free_test_environment(&env);
        return outcome;
    }
    run_probe(env_id, &env, driver, values, scope, limits, budget)
}

/// Connect the sidecar from the resolved plan and run the handshake, bounded by
/// the probe's shared budget.
fn establish(
    env: &Environment,
    driver_config: &DriverConfig,
    location: &RegistryLocation,
    plan: crate::transport::GrpcClientPlan,
    budget: ProbeBudget,
) -> Result<(), EnumerateOutcome> {
    if budget.remaining().is_none() {
        return Err(probe_timeout("the probe timed out before the handshake"));
    }
    // Hold the launcher idle stop off until the probe channel is installed;
    // otherwise the idle loop can stop the child between spawn and install.
    let _establishing = plan.launch.as_ref().map(launcher::establishing);
    // The shared launch-aware connect spawns or relaunches a host-launched
    // sidecar, so enumeration dials the child's chosen port instead of the
    // plan's placeholder.
    let sidecar = match env.connect_sidecar(&plan) {
        Ok(sidecar) => sidecar,
        Err(SidecarError::Config(error)) => {
            return Err(failure(error.sql_state(), error.to_string()));
        }
        Err(SidecarError::Launch(error)) => {
            return Err(state_failure(
                "08001",
                format!("Cannot start the sidecar: {error}"),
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
    match sidecar::run_handshake(sidecar.as_ref(), 0, handshake_deadline) {
        Ok(next_request_id) => {
            env.install_probe_session(location, driver_config, sidecar, plan, next_request_id);
            Ok(())
        }
        Err(EstablishFailure::Timeout(message)) => {
            sidecar.shutdown();
            Err(probe_timeout(format!("the handshake timed out: {message}")))
        }
        Err(EstablishFailure::Transport(error)) => {
            sidecar.shutdown();
            Err(state_failure("08001", error.to_string()))
        }
        Err(EstablishFailure::Rejected(message)) => {
            sidecar.shutdown();
            Err(state_failure("08001", message))
        }
        Err(EstablishFailure::Server(message)) => {
            sidecar.shutdown();
            Err(state_failure("HY000", message))
        }
        Err(EstablishFailure::Launch(error)) => {
            sidecar.shutdown();
            Err(state_failure(
                "08001",
                format!("Cannot start the sidecar: {error}"),
            ))
        }
    }
}

/// Check the capability, allocate one connection, probe it, then free both.
fn run_probe(
    env_id: EnvId,
    env: &Arc<Environment>,
    driver: &str,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
    budget: ProbeBudget,
) -> EnumerateOutcome {
    let advertised = env
        .sidecar_handle()
        .is_some_and(|sidecar| sidecar.capabilities().supports_enumeration);
    if !advertised {
        connect::free_test_environment(env);
        return EnumerateOutcome::Unsupported;
    }

    let Some(remaining) = budget.remaining() else {
        connect::free_test_environment(env);
        return probe_timeout("the probe timed out before alloc_connect");
    };
    let dbc = match connect::alloc_connect_with_deadline(env_id, env, Some(remaining)) {
        Ok(allocated) => allocated.dbc,
        Err(error) => {
            let _ = connect::finish_alloc_connect_error(env, error);
            let outcome = if budget.remaining().is_none() {
                probe_timeout("the probe timed out during alloc_connect")
            } else {
                outcome_from_diagnostics(env.diags())
            };
            connect::free_test_environment(env);
            return outcome;
        }
    };
    let outcome = probe_connection(env, &dbc, driver, values, scope, limits, budget);
    connect::free_test_connection(&dbc, env);
    outcome
}

/// Connect with the rendered values and send one `EnumerateRequest`, each under
/// the remaining probe budget.
fn probe_connection(
    env: &Environment,
    dbc: &Connection,
    driver: &str,
    values: &BTreeMap<String, String>,
    scope: EnumerateScope,
    limits: EnumerateLimits,
    budget: ProbeBudget,
) -> EnumerateOutcome {
    let connection_string = render_probe_string(driver, values);
    let Some(connect_deadline) = budget.remaining() else {
        return probe_timeout("the probe timed out before connect");
    };
    let return_code = connect::connect_with_string(dbc, &connection_string, Some(connect_deadline));
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return outcome_from_diagnostics(dbc.diags());
    }

    let Some(enumerate_deadline) = budget.remaining() else {
        return probe_timeout("the probe timed out before the enumerate request");
    };
    let reply = env.request_with_connection(
        dbc,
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
        Err(error) => transport_outcome(env, dbc, &error),
    }
}

/// Render the dialog's current values as a connection string with the
/// canonical quoting rule. No value is dropped, substituted, or rewritten.
fn render_values(values: &BTreeMap<String, String>) -> String {
    let mut connection_string = String::new();
    for (key, value) in values {
        connection_string.push_str(key);
        connection_string.push('=');
        connection_string.push_str(&crate::connstr::quote_value(value));
        connection_string.push(';');
    }
    connection_string
}

/// Render the probe string, prefixing the loaded driver identity as `DRIVER=`.
///
/// The host's connection-string parser uses the first occurrence of a repeated
/// keyword, so a `DRIVER=` value carried in the dialog values cannot route the
/// probe to a different driver key's session.
fn render_probe_string(driver: &str, values: &BTreeMap<String, String>) -> String {
    let rendered = render_values(values);
    let trimmed = driver.trim();
    if trimmed.is_empty() {
        return rendered;
    }
    format!("DRIVER={};{rendered}", crate::connstr::quote_value(trimmed))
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
fn transport_outcome(
    env: &Environment,
    dbc: &handles::Connection,
    error: &IpcError,
) -> EnumerateOutcome {
    if matches!(error, IpcError::Timeout { .. }) {
        return state_failure(
            "HYT00",
            format!("The enumeration request timed out: {error}"),
        );
    }
    if !error.transport_applied_fate() {
        let session = env.session_for_dbc(dbc);
        env.shutdown_on(&session);
    }
    state_failure("08S01", sidecar_communication_message("", error))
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
    use super::*;
    use crate::transport::GrpcClientPlan;

    #[test]
    fn probe_string_prefixes_the_loaded_driver_over_dialog_values() {
        let values = BTreeMap::from([
            ("DRIVER".to_owned(), "other-key".to_owned()),
            ("Server".to_owned(), "db".to_owned()),
        ]);
        let rendered = render_probe_string("flex-odbc-alt", &values);
        assert_eq!(rendered, "DRIVER=flex-odbc-alt;DRIVER=other-key;Server=db;");
        // First occurrence wins in the host's connection-string parser.
        let parsed =
            crate::connstr::ConnectionString::parse(&rendered).expect("parse probe string");
        assert_eq!(parsed.get("DRIVER"), Some("flex-odbc-alt"));
    }

    #[test]
    fn probe_string_without_a_loaded_driver_keeps_dialog_values() {
        let values = BTreeMap::from([("DRIVER".to_owned(), "other-key".to_owned())]);
        assert_eq!(render_probe_string("", &values), "DRIVER=other-key;");
        assert_eq!(
            render_probe_string("flex-odbc-alt", &BTreeMap::new()),
            "DRIVER=flex-odbc-alt;"
        );
    }

    fn launch_plan(driver: &str, idle_timeout: Option<Duration>) -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 0,
            server_name: "127.0.0.1".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: Some(crate::transport::LaunchPlan {
                key: launcher::LaunchKey {
                    driver: driver.to_owned(),
                },
                executable: std::path::PathBuf::from(r"C:\sidecar\mock.exe"),
                args: None,
                launch_timeout: None,
                idle_timeout,
                sha256: None,
            }),
        }
    }

    /// `establish` holds the launcher `establishing` guard across the handshake
    /// and installs the probe channel, then releases it on both success and
    /// failure.
    ///
    /// Seam note: `establish` runs through the existing fake sidecar
    /// connector/client seam without a transport, and the launcher count is
    /// read through the test-only `launcher::test_establishing_count` accessor
    /// alongside the existing test-only launcher accessors.
    #[test]
    fn establish_holds_the_launcher_establishing_guard_and_releases_it() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use flex_odbc_proto::{HelloResponse, OperationResponse};

        use crate::config::GrpcAuthKeys;
        use crate::ipc::PROTOCOL_VERSION;
        use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};

        let config = DriverConfig::test_grpc("https://127.0.0.1:443", GrpcAuthKeys::default());
        let location = RegistryLocation::for_connection(None);

        for (label, succeeds) in [("ok", true), ("fail", false)] {
            let driver = format!("enumerate-establishing-{}-{label}", std::process::id());
            let plan = launch_plan(&driver, None);
            let key = plan.launch.as_ref().expect("launch plan").key.clone();
            crate::launcher::test_create_entry(plan.launch.as_ref().expect("launch plan"));
            let client = Arc::new(FakeSidecarClient::new());
            if succeeds {
                client.push_reply(response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    ..Default::default()
                }));
                client.push_reply(response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }));
            } else {
                client.push_failure(IpcError::Closed);
            }
            let observed = Arc::new(AtomicUsize::new(0));
            let callback_count = Arc::clone(&observed);
            let callback_key = key.clone();
            client.set_on_request(move |_| {
                let count = crate::launcher::test_establishing_count(&callback_key)
                    .expect("the launch entry exists");
                callback_count.fetch_max(count, Ordering::SeqCst);
            });
            let connector: Arc<dyn crate::sidecar::SidecarConnector> =
                Arc::new(FakeSidecarConnector::new(client));
            let env = Arc::new(Environment::with_connector(connector));

            let result = establish(
                &env,
                &config,
                &location,
                plan,
                ProbeBudget::new(Duration::from_secs(5)),
            );

            assert_eq!(
                observed.load(Ordering::SeqCst),
                1,
                "{label}: the guard is held during the handshake"
            );
            assert_eq!(
                crate::launcher::test_establishing_count(&key),
                Some(0),
                "{label}: the guard is released when establish returns"
            );
            if succeeds {
                assert!(result.is_ok(), "the fake handshake establishes the probe");
            } else {
                assert!(
                    matches!(
                        result,
                        Err(EnumerateOutcome::Failed {
                            sql_state: Some(ref state),
                            ..
                        }) if state == "08001"
                    ),
                    "a transport failure maps to 08001"
                );
            }
            drop(env);
        }
    }
}
