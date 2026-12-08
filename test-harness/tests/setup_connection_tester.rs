//! SDK conformance: the setup dialog's production connection tester.
//!
//! `HostConnectionTester` runs the host's in-process environment -> connect
//! (`SQL_DRIVER_NOPROMPT`) -> free path against the mock sidecar. These tests
//! cover one spawn per call, reaping on success and failure, inline
//! discovery/spawn failures, and the no-write Test guarantee. No window is
//! created.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use flex_odbc::odbc::ffi::HostConnectionTester;
use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup::dialog::{
    ConnectionTester, DialogModel, TestOutcome, TestRequest, TestStatus,
};
use flex_odbc::setup::engine::{DialogPlan, Mode};
use flex_odbc::setup::provider::SetupScope;
use flex_odbc::setup::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc::setup::schema;
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
const CONFIG_ENV: &str = "FLEX_ODBC_CONFIG";
const SQLSTATE_ENV: &str = "MOCK_SIDECAR_SQLSTATE";
const MESSAGE_ENV: &str = "MOCK_SIDECAR_MESSAGE";

const SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "UID", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password"}
    ]
  }]
}"#;

/// Sets an environment variable and restores the previous value on drop.
struct EnvGuard {
    name: &'static str,
    previous: Option<OsString>,
}

impl EnvGuard {
    fn set(name: &'static str, value: &str) -> Self {
        let previous = std::env::var_os(name);
        // SAFETY: harness runs are serial (`--test-threads=1`).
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

/// A unique `HKCU\SOFTWARE\FlexOdbcTests\setup-connection-tester-...` tree.
struct TestRoot(String);

impl TestRoot {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(format!(
            r"SOFTWARE\FlexOdbcTests\setup-connection-tester-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = platform_registry::delete(platform_registry::Root::CurrentUser, &self.0);
    }
}

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn request() -> TestRequest {
    TestRequest {
        mode: Mode::Add,
        driver: "flex-odbc".to_owned(),
        dsn: Some("FlexOdbcTest".to_owned()),
        values: values(&[("Server", "db"), ("UID", "user"), ("PWD", "hunter2")]),
        secret_keys: vec!["PWD".to_owned()],
    }
}

fn model() -> DialogModel {
    let plan = DialogPlan {
        mode: Mode::Add,
        policy: Mode::Add.policy(),
        driver: "flex-odbc".to_owned(),
        dsn: Some("FlexOdbcTest".to_owned()),
        scope: SetupScope::User,
        schema: schema::Schema::parse(SCHEMA).expect("schema"),
        values: values(&[("Server", "db"), ("UID", "user"), ("PWD", "hunter2")]),
        secret_keys: vec!["PWD".to_owned()],
        required_only: false,
    };
    DialogModel::new(&plan)
}

fn count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

#[test]
fn a_successful_test_spawns_connects_and_reaps_one_sidecar() {
    let config = SidecarConfig::new(Path::new(MOCK));
    let root = TestRoot::new();
    let _root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);

    let outcome = HostConnectionTester::new().test(&request());

    assert_eq!(outcome, TestOutcome::Success);
    let report = config.reported();
    assert_eq!(count(&report, "request alloc_env"), 1, "{report}");
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_env"), 1, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the sidecar was not reaped"
    );
}

#[test]
fn a_connect_failure_maps_the_sqlstate_and_still_reaps() {
    let config = SidecarConfig::new(Path::new(MOCK));
    config.set_mode("fail");
    let root = TestRoot::new();
    let _root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);
    let _state = EnvGuard::set(SQLSTATE_ENV, "08001");
    let _message = EnvGuard::set(MESSAGE_ENV, "test connect failed");

    let outcome = HostConnectionTester::new().test(&request());

    assert_eq!(
        outcome,
        TestOutcome::Failed {
            sql_state: Some("08001".to_owned()),
            message: "test connect failed".to_owned(),
        }
    );
    let report = config.reported();
    assert_eq!(count(&report, "request free_connect"), 1, "{report}");
    assert_eq!(count(&report, "request free_env"), 1, "{report}");
    assert!(
        process_exited(config.read_pid()),
        "the failed sidecar was not reaped"
    );
    config.clear_mode();
}

#[test]
fn a_discovery_or_spawn_failure_is_an_inline_failure() {
    let directory = tempfile::tempdir().expect("tempdir");
    let root = TestRoot::new();
    let _root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);

    // Missing configuration: discovery fails, the environment is host-only,
    // and the connect path reports the stored failure.
    let missing = directory.path().join("missing.properties");
    let missing = missing.to_string_lossy().into_owned();
    let config = EnvGuard::set(CONFIG_ENV, &missing);
    let outcome = HostConnectionTester::new().test(&request());
    assert!(matches!(outcome, TestOutcome::Failed { .. }), "{outcome:?}");
    drop(config);

    // An absolute command that cannot be spawned: environment allocation fails
    // with a message, not a panic.
    let config_path = directory.path().join("driver.properties");
    std::fs::write(
        &config_path,
        "implementation.cmd=C:\\does-not-exist\\flex-odbc-sidecar.exe\n\
         protocol.type=protobuf\n\
         ipc.mode=pipe\n",
    )
    .expect("write the driver config");
    let config_path = config_path.to_string_lossy().into_owned();
    let _config = EnvGuard::set(CONFIG_ENV, &config_path);
    match HostConnectionTester::new().test(&request()) {
        TestOutcome::Failed { message, .. } => assert!(!message.is_empty()),
        other => panic!("expected an inline failure, got {other:?}"),
    }
}

#[test]
fn one_click_spawns_exactly_one_sidecar() {
    let config = SidecarConfig::new(Path::new(MOCK));
    let root = TestRoot::new();
    let _root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);
    let mut tester = HostConnectionTester::new();

    assert_eq!(tester.test(&request()), TestOutcome::Success);
    assert_eq!(count(&config.reported(), "request alloc_env"), 1);

    assert_eq!(tester.test(&request()), TestOutcome::Success);
    assert_eq!(
        count(&config.reported(), "request alloc_env"),
        2,
        "two clicks must spawn two environments, never one or more than two"
    );
    assert!(
        process_exited(config.read_pid()),
        "the last sidecar was not reaped"
    );
}

#[test]
fn a_successful_test_in_add_mode_writes_no_dsn() {
    let config = SidecarConfig::new(Path::new(MOCK));
    let root = TestRoot::new();
    let _root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);
    let mut model = model();
    let mut tester = HostConnectionTester::new();

    assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);

    let ini = OdbcIni::from_env();
    assert!(
        ini.read_dsn("FlexOdbcTest")
            .expect("read the injected root")
            .is_none(),
        "Test created a DSN"
    );
    assert!(
        ini.data_sources(Scope::User)
            .expect("user sources")
            .is_empty(),
        "Test wrote the user scope"
    );
    assert!(
        process_exited(config.read_pid()),
        "the test sidecar was not reaped"
    );
}
