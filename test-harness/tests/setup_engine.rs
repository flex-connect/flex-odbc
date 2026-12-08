//! SDK conformance: the shared setup engine through the stub provider.
//!
//! Every test drives `flex-odbc-stub-provider` through `SetupEngine`, so the
//! engine's prefill/completion/validation, its one-retry rule, and registry
//! persistence run end to end. The registry root is injected so no test touches
//! a real DSN.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup::engine::{
    DialogOutcome, EngineError, Mode, Outcome, ProblemKind, RunOptions, ScriptedDialog, SetupEngine,
};
use flex_odbc::setup::provider::{ProviderError, SetupProvider};
use flex_odbc::setup::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};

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

/// Clears or sets [`ODBCINI_ROOT_ENV`] and restores the previous value.
struct EnvGuard {
    previous: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn set(value: &str) -> Self {
        let previous = std::env::var_os(ODBCINI_ROOT_ENV);
        // SAFETY: setup tests run serially (--test-threads=1).
        unsafe { std::env::set_var(ODBCINI_ROOT_ENV, value) };
        Self { previous }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe {
            match self.previous.take() {
                Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                None => std::env::remove_var(ODBCINI_ROOT_ENV),
            }
        }
    }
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
        let _ = platform_registry::delete(platform_registry::Root::CurrentUser, &self.0);
    }
}

fn fixture() -> (OdbcIni, TestRoot, EnvGuard) {
    let root = TestRoot::new();
    let env = EnvGuard::set(&root.0);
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
