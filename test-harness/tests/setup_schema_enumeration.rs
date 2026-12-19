// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: schema/database enumeration over the real channel
//! (ADR 0019).
//!
//! `setup_engine::enumerate` runs one host-internal environment -> sidecar ->
//! connection -> connect -> `EnumerateRequest` -> free cycle against the mock.
//! These tests cover the capability gate (no probe on the wire), both scopes,
//! the forwarded bounds, the unsupported and truncated replies, teardown, the
//! probe deadline, a mid-call transport failure, and the connect path's
//! no-enumerate guarantee. No handle is application-visible and no window is
//! created.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc::config::DriverConfig;
use flex_odbc::odbc::enumerate::enumerate;
use flex_odbc::setup_engine::enumerate::{
    DEFAULT_MAX_ITEMS, EnumerateLimits, EnumerateOutcome, EnumerateScope,
};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

fn mock() -> &'static Path {
    Path::new(MOCK)
}

fn values() -> BTreeMap<String, String> {
    [("Server", "db"), ("UID", "user"), ("PWD", "hunter2")]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn driver_config() -> DriverConfig {
    DriverConfig::load()
        .expect("the fixture driver key loads")
        .config
}

fn count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn index(report: &str, line: &str) -> Option<usize> {
    report.lines().position(|candidate| candidate == line)
}

fn state(outcome: &EnumerateOutcome) -> Option<&str> {
    match outcome {
        EnumerateOutcome::Failed { sql_state, .. } => sql_state.as_deref(),
        _ => None,
    }
}

#[test]
fn hello_request_advertises_enumeration_unconditionally() {
    // With no enumeration fixture the mock omits the capability bit. The host
    // still completes its hello handshake and never sends a probe frame; the
    // host's own `supports_enumeration = true` bit is asserted by
    // `sdk/src/sidecar.rs`'s handshake test because the mock's report records
    // request names only.
    let config = SidecarConfig::new(mock());
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits::default(),
    );

    assert_eq!(outcome, EnumerateOutcome::Unsupported);
    let report = config.reported();
    assert_eq!(count(&report, "request hello"), 1, "{report}");
    assert_eq!(count(&report, "request alloc_env"), 1, "{report}");
    assert_eq!(count(&report, "request alloc_connect"), 0, "{report}");
    assert_eq!(count(&report, "request connect"), 0, "{report}");
    assert_eq!(count(&report, "request enumerate"), 0, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_databases_returns_the_scripted_names() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales,Warehouse");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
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
    let report = config.reported();
    assert_eq!(count(&report, "request alloc_connect"), 1, "{report}");
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert_eq!(count(&report, "request enumerate"), 1, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_schemas_returns_the_scripted_names() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE_SCHEMAS", "dbo,audit");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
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
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_forwards_connection_id_and_max_items() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "One,Two,Three");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits {
            max_items: 2,
            ..EnumerateLimits::default()
        },
    );

    // The mock applies the forwarded bound and sets `truncated`, so a bounded
    // request reached it. The frame order proves the probe is connection
    // scoped: `alloc_connect` then `connect` then `enumerate`.
    assert_eq!(
        outcome,
        EnumerateOutcome::Enumerated {
            names: vec!["One".to_owned(), "Two".to_owned()],
            truncated: true,
        }
    );
    let report = config.reported();
    let connect = index(&report, "request connect").expect("connect frame");
    let probe = index(&report, "request enumerate").expect("enumerate frame");
    assert!(connect < probe, "{report}");
    assert!(
        index(&report, "request alloc_connect").expect("alloc_connect frame") < connect,
        "{report}"
    );
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_scope_unsupported_reply_is_unsupported() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales");
    config.set_env("MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES", "databases");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits::default(),
    );

    assert_eq!(outcome, EnumerateOutcome::Unsupported);
    let report = config.reported();
    assert_eq!(count(&report, "request enumerate"), 1, "{report}");
    assert_eq!(count(&report, "request free_connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_env"), 1, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_truncated_prefix() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "One,Two,Three");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits {
            max_items: 2,
            ..EnumerateLimits::default()
        },
    );

    assert_eq!(
        outcome,
        EnumerateOutcome::Enumerated {
            names: vec!["One".to_owned(), "Two".to_owned()],
            truncated: true,
        }
    );
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_frees_the_connection_and_environment() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits::default(),
    );

    assert!(matches!(outcome, EnumerateOutcome::Enumerated { .. }));
    let report = config.reported();
    assert_eq!(count(&report, "request free_connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_env"), 1, "{report}");
    let free_connect = index(&report, "request free_connect").expect("free_connect");
    let free_env = index(&report, "request free_env").expect("free_env");
    assert!(free_connect < free_env, "the DBC must free before the ENV");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_hung_sidecar_times_out_hyt00() {
    let config = SidecarConfig::new(mock());
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales");
    config.set_env("MOCK_SIDECAR_ENUMERATE_HANG_MS", "500");
    let driver = driver_config();

    let started = Instant::now();
    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits {
            deadline: Duration::from_millis(100),
            ..EnumerateLimits::default()
        },
    );

    assert_eq!(state(&outcome), Some("HYT00"), "{outcome:?}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the probe outlived its deadline: {:?}",
        started.elapsed()
    );
    // The session stays usable after the missed deadline, so teardown still
    // frees the connection and the environment.
    let report = config.reported();
    assert_eq!(count(&report, "request free_connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_env"), 1, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn enumerate_transport_error_shuts_down_the_sidecar() {
    let config = SidecarConfig::new(mock());
    // The mock answers `connect` and dies before the next frame, so the
    // `enumerate` request fails on a dead transport.
    config.set_mode("die-after-connect");
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales");
    let driver = driver_config();

    let outcome = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits::default(),
    );

    assert_eq!(state(&outcome), Some("08S01"), "{outcome:?}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );

    // The failure is per-probe: a later probe rebuilds the channel with a
    // fresh sidecar child.
    config.clear_mode();
    let rebuilt = enumerate(
        &driver,
        &values(),
        EnumerateScope::Databases,
        EnumerateLimits::default(),
    );
    assert!(
        matches!(rebuilt, EnumerateOutcome::Enumerated { .. }),
        "{rebuilt:?}"
    );
    assert!(
        process_exited(config.read_pid()),
        "the rebuilt sidecar was not reaped"
    );
}

/// The cross-implementation tier: every sidecar the run configures through
/// `FLEX_ODBC_CONFORMANCE_SIDECARS` answers the setup probe consistently.
/// Enumeration is not an ODBC function, so the harness CLI has no mode for it;
/// this test uses the existing command fixture and returns when the tier is
/// absent.
#[test]
fn configured_sample_sidecars_answer_enumeration_consistently() {
    let commands = configured_sidecar_commands();
    if commands.is_empty() {
        return;
    }

    for command in &commands {
        let _config = SidecarConfig::from_command(command);
        let driver = driver_config();
        for scope in [EnumerateScope::Databases, EnumerateScope::Schemas] {
            let outcome = enumerate(&driver, &values(), scope, EnumerateLimits::default());
            match outcome {
                EnumerateOutcome::Unsupported => {}
                EnumerateOutcome::Enumerated { names, truncated } => {
                    let mut seen = HashSet::new();
                    for name in &names {
                        assert!(
                            seen.insert(name.clone()),
                            "duplicate name {name:?} from {command} for {scope:?}: {names:?}"
                        );
                    }
                    for pair in names.windows(2) {
                        assert!(
                            pair[0].to_lowercase() <= pair[1].to_lowercase(),
                            "names are not case-insensitively ascending from {command} \
                             for {scope:?}: {names:?}"
                        );
                    }
                    assert!(
                        !truncated || names.len() >= DEFAULT_MAX_ITEMS as usize,
                        "truncated says more names exist, but only {} came back from \
                         {command} for {scope:?}",
                        names.len()
                    );
                }
                EnumerateOutcome::Failed { sql_state, message } => panic!(
                    "enumeration failed against {command} for {scope:?}: {sql_state:?} {message}"
                ),
            }
        }
    }
}

#[test]
fn connect_path_sends_no_enumerate() {
    let config = SidecarConfig::new(mock());
    // The sidecar advertises the capability, so a missing probe cannot be
    // blamed on the gate.
    config.set_env("MOCK_SIDECAR_ENUMERATE", "Sales");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut output = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut output);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free the connection");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free the environment");

    let report = config.reported();
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert_eq!(count(&report, "request enumerate"), 0, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}
