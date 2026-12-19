// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the shared setup engine through the stub provider.
//!
//! Every test drives `flex-odbc-stub-provider` through `SetupEngine`, so the
//! engine's prefill/completion/validation, its one-retry rule, and registry
//! persistence run end to end. The registry root is injected so no test touches
//! a real DSN.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup_engine::dialog::ScriptedEnumerator;
use flex_odbc::setup_engine::engine::{
    DialogOutcome, EngineError, Mode, Outcome, ProblemKind, RunOptions, ScriptedDialog, SetupEngine,
};
use flex_odbc::setup_engine::enumerate::EnumerateOutcome;
use flex_odbc::setup_engine::provider::{ProviderError, SetupProvider};
use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc_test_support::EnvGuard;

const STUB: &str = env!("CARGO_BIN_EXE_flex-odbc-stub-provider");

const TEST_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433},
      {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
      {"key": "Authentication", "label": "Authentication", "type": "enum", "choices": ["sql", "windows"], "default": "sql"},
      {"key": "PWD", "label": "Password", "type": "password"}
    ]
  }]
}"#;

fn quoted_stub() -> String {
    // The path may contain spaces, so it must be quoted in the command line.
    format!("\"{STUB}\"")
}

fn provider(mode: &str) -> SetupProvider {
    SetupProvider::from_command(&format!("{} --mode {mode}", quoted_stub()))
        .expect("the stub provider command")
}

fn provider_with_args(arguments: &str) -> SetupProvider {
    SetupProvider::from_command(&format!("{} {arguments}", quoted_stub()))
        .expect("the stub provider command")
}

fn engine(mode: &str) -> SetupEngine {
    engine_with(provider(mode))
}

fn engine_with(provider: SetupProvider) -> SetupEngine {
    SetupEngine::from_schema_text("Sample Driver", TEST_SCHEMA, Some(provider))
        .expect("the test schema")
}

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

/// A unique `HKCU\SOFTWARE\FlexOdbcTests\setup-engine-harness-...` tree.
struct TestRoot(String);

impl TestRoot {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(format!(
            r"SOFTWARE\FlexOdbcTests\setup-engine-harness-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        platform_registry::delete(platform_registry::Root::CurrentUser, &self.0).unwrap_or(());
    }
}

fn fixture() -> (OdbcIni, TestRoot, EnvGuard) {
    let root = TestRoot::new();
    let env = EnvGuard::new();
    env.set(ODBCINI_ROOT_ENV, &root.0);
    let ini = OdbcIni::from_env();
    (ini, root, env)
}

fn add_options(dsn: &str) -> RunOptions {
    let mut options = RunOptions::new(Mode::Add, Scope::User);
    options.dsn = Some(dsn.to_owned());
    options
}

#[test]
fn ok_add_round_trips_values_and_persists_defaults() {
    let (ini, _root, _env) = fixture();
    let engine = engine("ok");
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db.example")]);

    let outcome = engine.run(&ini, &options, None).expect("run");
    let Outcome::Saved {
        dsn,
        values: saved,
        diagnostics,
    } = outcome
    else {
        panic!("expected Saved");
    };
    assert_eq!(dsn, "Sales");
    assert!(diagnostics.is_empty());
    assert!(!saved.contains_key("PWD"));
    assert_eq!(saved.get("Server").map(String::as_str), Some("db.example"));
    assert_eq!(saved.get("Port").map(String::as_str), Some("1433"));
    assert_eq!(saved.get("Encrypt").map(String::as_str), Some("true"));
    assert_eq!(saved.get("Authentication").map(String::as_str), Some("sql"));

    let entry = ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.driver(), Some("Sample Driver"));
    for (key, value) in &saved {
        assert_eq!(entry.get(key), Some(value.as_str()), "{key}");
    }
}

#[test]
fn provider_replaces_the_dialog() {
    let (ini, _root, _env) = fixture();
    let engine = engine("ok");
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let mut dialog = ScriptedDialog::new([DialogOutcome::Cancel]);
    let outcome = engine.run(&ini, &options, Some(&mut dialog)).expect("run");
    assert!(matches!(outcome, Outcome::Saved { .. }));
    assert!(dialog.observed().is_empty());
}

#[test]
fn cancel_add_and_configure_write_nothing() {
    let (ini, _root, _env) = fixture();
    let engine = engine("cancel");

    let mut add = add_options("Sales");
    add.explicit = values(&[("Server", "db")]);
    assert_eq!(
        engine.run(&ini, &add, None).expect("run"),
        Outcome::Cancelled
    );
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert!(ini.data_sources(Scope::User).expect("sources").is_empty());

    ini.write_dsn(
        Scope::User,
        "Existing",
        "Sample Driver",
        &values(&[("Server", "old")]),
    )
    .expect("seed");
    let mut configure = RunOptions::new(Mode::Configure, Scope::User);
    configure.dsn = Some("Existing".to_owned());
    assert_eq!(
        engine.run(&ini, &configure, None).expect("run"),
        Outcome::Cancelled
    );
    assert_eq!(
        ini.read_dsn_in(Scope::User, "Existing")
            .expect("read")
            .expect("present")
            .get("Server"),
        Some("old")
    );
}

#[test]
fn invalid_first_recovers_on_retry() {
    let (ini, _root, _env) = fixture();
    let engine = engine("invalid-first");
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine.run(&ini, &options, None).expect("run");
    let Outcome::Saved { values: saved, .. } = outcome else {
        panic!("expected Saved");
    };
    assert!(!saved.contains_key("__invalid"));
    assert_eq!(saved.get("Server").map(String::as_str), Some("db"));

    let entry = ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("__invalid"), None);
    for (key, value) in &saved {
        assert_eq!(entry.get(key), Some(value.as_str()), "{key}");
    }
}

#[test]
fn always_invalid_exhausts_the_retry() {
    let (ini, _root, _env) = fixture();
    let engine = engine("always-invalid");
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    match engine.run(&ini, &options, None) {
        Err(EngineError::ProviderInvalid { problems }) => {
            assert_eq!(problems.len(), 1);
            assert_eq!(problems[0].key, "__invalid");
            assert_eq!(problems[0].kind, ProblemKind::UnknownProperty);
        }
        other => panic!("expected ProviderInvalid, got {other:?}"),
    }
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
}

#[test]
fn provider_rename_is_pinned_in_add_and_ignored_in_configure() {
    let (ini, _root, _env) = fixture();
    let engine = engine("rename");

    let mut add = add_options("Sales");
    add.explicit = values(&[("Server", "db")]);
    let outcome = engine.run(&ini, &add, None).expect("run");
    let Outcome::Saved { dsn, .. } = outcome else {
        panic!("expected Saved");
    };
    assert_eq!(dsn, "Sales");
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );
    assert!(
        ini.read_dsn_in(Scope::User, "Sales-new")
            .expect("read")
            .is_none(),
        "a supplied add name is pinned against a provider rename"
    );

    ini.write_dsn(
        Scope::User,
        "Original",
        "Sample Driver",
        &values(&[("Server", "old")]),
    )
    .expect("seed");
    let mut configure = RunOptions::new(Mode::Configure, Scope::User);
    configure.dsn = Some("Original".to_owned());
    configure.explicit = values(&[("Server", "new")]);
    let outcome = engine.run(&ini, &configure, None).expect("run");
    let Outcome::Saved { dsn, .. } = outcome else {
        panic!("expected Saved");
    };
    assert_eq!(dsn, "Original");
    assert!(
        ini.read_dsn_in(Scope::User, "Original-new")
            .expect("read")
            .is_none()
    );
    assert_eq!(
        ini.read_dsn_in(Scope::User, "Original")
            .expect("read")
            .expect("present")
            .get("Server"),
        Some("new")
    );
}

#[test]
fn malformed_and_empty_providers_are_provider_errors() {
    for mode in ["malformed", "empty"] {
        let (ini, _root, _env) = fixture();
        let engine = engine(mode);
        let mut options = add_options("Sales");
        options.explicit = values(&[("Server", "db")]);

        assert!(
            matches!(
                engine.run(&ini, &options, None),
                Err(EngineError::Provider(ProviderError::Malformed(_)))
            ),
            "{mode}"
        );
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
    }
}

#[test]
fn a_timed_out_provider_is_a_provider_error() {
    let (ini, _root, _env) = fixture();
    let engine = engine_with(provider("slow").with_timeout(Duration::from_millis(200)));
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    assert!(matches!(
        engine.run(&ini, &options, None),
        Err(EngineError::Provider(ProviderError::Timeout))
    ));
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
}

#[test]
fn connect_prompt_returns_explicit_secret_and_never_writes() {
    let (ini, _root, _env) = fixture();
    let engine = engine("ok");
    let mut options = RunOptions::new(Mode::ConnectPrompt, Scope::User);
    options.dsn = Some("Prompt".to_owned());
    options.explicit = values(&[("Server", "db"), ("PWD", "secret")]);

    let outcome = engine.run(&ini, &options, None).expect("run");
    let Outcome::Connected {
        values: connected,
        diagnostics,
    } = outcome
    else {
        panic!("expected Connected");
    };
    assert_eq!(connected.get("Server").map(String::as_str), Some("db"));
    assert_eq!(connected.get("PWD").map(String::as_str), Some("secret"));
    assert_eq!(connected.get("Port").map(String::as_str), Some("1433"));
    assert!(diagnostics.is_empty());
    assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
}

#[test]
fn provider_request_carries_dsn_scope_and_hwnd_end_to_end() {
    let (ini, _root, _env) = fixture();
    let engine = engine("ok");
    let mut options = RunOptions::new(Mode::Add, Scope::System);
    options.dsn = Some("SystemSales".to_owned());
    options.hwnd = Some("0x1234".to_owned());
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine.run(&ini, &options, None).expect("run");
    let Outcome::Saved { dsn, .. } = outcome else {
        panic!("expected Saved");
    };
    assert_eq!(dsn, "SystemSales");

    let entry = ini
        .read_dsn_in(Scope::System, "SystemSales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.driver(), Some("Sample Driver"));
    assert_eq!(
        ini.data_sources(Scope::System)
            .expect("sources")
            .get("SystemSales")
            .map(String::as_str),
        Some("Sample Driver")
    );
    assert!(
        ini.read_dsn_in(Scope::User, "SystemSales")
            .expect("read")
            .is_none()
    );
}

/// A unique path under the process temp directory; the caller removes it.
fn temp_path(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "flex-odbc-{tag}-{}-{}.json",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// The enumeration the stub provider echoed from its re-invocation request.
fn echoed_enumeration(outcome: &Outcome) -> serde_json::Value {
    let Outcome::Saved { diagnostics, .. } = outcome else {
        panic!("expected Saved, got {outcome:?}");
    };
    assert_eq!(diagnostics.len(), 1, "one echo diagnostic: {diagnostics:?}");
    assert_eq!(diagnostics[0].severity, "info");
    serde_json::from_str(&diagnostics[0].message).expect("the echoed enumeration JSON")
}

#[test]
fn provider_enumerate_action_returns_names_on_reinvocation() {
    let (ini, _root, _env) = fixture();
    let engine = engine("enumerate-databases");
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
        truncated: false,
    }]);
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine
        .run_with_enumerator(&ini, &options, None, &mut enumerator)
        .expect("run");
    let echoed = echoed_enumeration(&outcome);
    assert_eq!(echoed["supported"], true);
    assert_eq!(echoed["scope"], "databases");
    assert_eq!(echoed["names"], serde_json::json!(["Sales", "Warehouse"]));
    assert_eq!(echoed["truncated"], false);
    assert_eq!(echoed["diagnostics"], serde_json::json!([]));
    assert_eq!(enumerator.observed().len(), 1, "one host service call");
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );
}

#[test]
fn provider_unsupported_is_supported_false_with_no_diagnostics() {
    let (ini, _root, _env) = fixture();
    let engine = engine("enumerate-unsupported");
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Unsupported]);
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine
        .run_with_enumerator(&ini, &options, None, &mut enumerator)
        .expect("run");
    let echoed = echoed_enumeration(&outcome);
    assert_eq!(echoed["supported"], false);
    assert_eq!(echoed["scope"], "databases");
    assert_eq!(echoed["names"], serde_json::json!([]));
    assert_eq!(echoed["truncated"], false);
    assert_eq!(echoed["diagnostics"], serde_json::json!([]));
    assert_eq!(enumerator.observed().len(), 1);
}

#[test]
fn provider_failed_enumeration_carries_diagnostics() {
    let (ini, _root, _env) = fixture();
    let engine = engine("enumerate-failed");
    let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
        sql_state: Some("08001".to_owned()),
        message: "connection refused".to_owned(),
    }]);
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine
        .run_with_enumerator(&ini, &options, None, &mut enumerator)
        .expect("run");
    let echoed = echoed_enumeration(&outcome);
    assert_eq!(echoed["supported"], true);
    assert_eq!(echoed["names"], serde_json::json!([]));
    assert_eq!(echoed["truncated"], false);
    let diagnostics = echoed["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 1, "one enumeration diagnostic");
    let message = diagnostics[0]["message"].as_str().expect("message");
    assert!(message.contains("08001"), "{message}");
    assert!(message.contains("connection refused"), "{message}");
    assert_eq!(enumerator.observed().len(), 1);
    // An enumeration failure is informational: the dialog still saves.
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );
}

#[test]
fn provider_without_enumerate_action_is_unchanged() {
    let (ini, _root, _env) = fixture();
    let recorded = temp_path("provider-request");
    let engine = engine_with(provider_with_args(&format!(
        "--mode ok --record-request \"{}\"",
        recorded.display()
    )));
    // An empty script fails closed, so any host service call is a defect.
    let mut enumerator = ScriptedEnumerator::new([]);
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    let outcome = engine
        .run_with_enumerator(&ini, &options, None, &mut enumerator)
        .expect("run");
    assert!(matches!(outcome, Outcome::Saved { .. }));
    assert!(
        enumerator.observed().is_empty(),
        "a provider that never asks performs no enumeration"
    );

    let request: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&recorded).expect("the recorded provider request"))
            .expect("request JSON");
    let mut keys: Vec<&str> = request
        .as_object()
        .expect("the request is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "contract",
            "driver",
            "dsn",
            "enumeration",
            "flags",
            "hwnd",
            "mode",
            "retry",
            "schema",
            "scope",
            "secret_keys",
            "values"
        ],
        "the pre-change request shape plus the optional enumeration field"
    );
    assert_eq!(request["enumeration"], serde_json::Value::Null);
    drop(std::fs::remove_file(&recorded));
}

#[test]
fn provider_enumerate_without_a_scope_is_a_provider_error() {
    let (ini, _root, _env) = fixture();
    let engine = engine("enumerate-no-scope");
    let mut enumerator = ScriptedEnumerator::new([]);
    let mut options = add_options("Sales");
    options.explicit = values(&[("Server", "db")]);

    assert!(matches!(
        engine.run_with_enumerator(&ini, &options, None, &mut enumerator),
        Err(EngineError::Provider(_))
    ));
    assert!(
        enumerator.observed().is_empty(),
        "a malformed action runs no probe"
    );
    assert!(
        ini.read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
}
