// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::err_expect)]
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the headless `ConfigDSN` path.
//!
//! Every test drives `flex_odbc_setup::config_dsn::config_dsn` (the safe path
//! behind the exports) against an injected `ODBC.INI` root and the stub setup
//! provider, so no test touches a real DSN.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup_engine::engine::{
    Confirmation, DialogOutcome, Mode, NameField, ScriptedConfirm, ScriptedDialog, SetupEngine,
};
use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc_setup::attributes::Attributes;
use flex_odbc_setup::config_dsn::{
    ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN, config_dsn, config_dsn_with,
};
use flex_odbc_setup::installer::{
    ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_INVALID_DSN, ODBC_ERROR_INVALID_KEYWORD_VALUE,
    ODBC_ERROR_INVALID_REQUEST_TYPE, ODBC_ERROR_REQUEST_FAILED, ODBC_ERROR_USER_CANCELED,
};
use flex_odbc_test_support::{DriverConfigFixture, EnvGuard};

const STUB: &str = env!("CARGO_BIN_EXE_flex-odbc-stub-provider");
const CONFIG_MODE_ENV: &str = "FLEX_ODBC_CONFIG_MODE";
const PANIC_DROP_ENV: &str = "FLEX_ODBC_Q8_PANIC_DROP";

const TEST_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433},
      {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
      {"key": "Authentication", "label": "Authentication", "type": "enum", "choices": ["sql", "windows"], "default": "sql"},
      {"key": "PWD", "label": "Password", "type": "password"},
      {"key": "ApiKey", "label": "API key", "type": "string", "secret": true}
    ]
  }, {
    "name": "Advanced",
    "properties": [
      {"key": "Timeout", "label": "Timeout", "type": "int", "default": 30}
    ]
  }]
}"#;

const SCHEMA_WITHOUT_PWD: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433}
    ]
  }]
}"#;

/// A unique `HKCU\SOFTWARE\FlexOdbcTests\setup-config-dsn-...` tree.
struct TestRoot(String);

impl TestRoot {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(format!(
            r"SOFTWARE\FlexOdbcTests\setup-config-dsn-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        if let Err(code) = platform_registry::delete(platform_registry::Root::CurrentUser, &self.0)
        {
            let message = format!(
                "failed to delete test registry key {}: Win32 error {}",
                self.0, code
            );
            if std::thread::panicking() {
                eprintln!("{message}");
            } else {
                panic!("{message}");
            }
        }
    }
}

struct Fixture {
    _root: TestRoot,
    _root_guard: EnvGuard,
    _config: DriverConfigFixture,
    _mode: EnvGuard,
    ini: OdbcIni,
}

/// Build a driver configuration in a temp directory and point the host at it.
fn setup_fixture(mode: &str, schema: Option<&str>, provider: Option<&str>) -> Fixture {
    let provider_args = provider.map(|provider| format!("--mode {provider}"));
    build_fixture(mode, schema, provider_args.as_deref())
}

/// Build a fixture whose provider receives `provider_args` in addition to the
/// stub path.
fn build_fixture(mode: &str, schema: Option<&str>, provider_args: Option<&str>) -> Fixture {
    let config = DriverConfigFixture::new();
    config.set("ProtocolType", "protobuf");
    config.set("TransportEndpoint", "https://127.0.0.1:1");
    // A loopback endpoint needs a credential to load; the connection tester
    // never reaches the listener.
    let token = config.dir().join("token");
    std::fs::write(&token, "setup-token\n").expect("write the token");
    config.set("TransportTokenFile", &token.display().to_string());
    if let Some(text) = schema {
        let path = config.dir().join("setup-schema.json");
        std::fs::write(&path, text).expect("write the setup schema");
        config.set("SetupSchema", &path.display().to_string());
    }
    if let Some(args) = provider_args {
        config.set("SetupProvider", &format!("\"{STUB}\" {args}"));
    }

    let mode_guard = EnvGuard::new();
    mode_guard.set(CONFIG_MODE_ENV, mode);
    let root = TestRoot::new();
    let root_guard = EnvGuard::new();
    root_guard.set(ODBCINI_ROOT_ENV, &root.0);
    let ini = OdbcIni::from_env();

    Fixture {
        _root: root,
        _config: config,
        _mode: mode_guard,
        _root_guard: root_guard,
        ini,
    }
}

/// A key-name component longer than 255 characters makes
/// `RegDeleteTreeW` fail with `ERROR_INVALID_PARAMETER` without touching any
/// existing key, so `TestRoot::drop` must record the failure instead of
/// discarding it.
#[test]
fn failed_test_root_delete_panics_with_the_path_and_error() {
    let path = format!(r"SOFTWARE\FlexOdbcTests\delete-error-{}", "a".repeat(300));
    let code = platform_registry::delete(platform_registry::Root::CurrentUser, &path)
        .expect_err("an over-long key name must fail deletion");
    assert_eq!(code, 87, "ERROR_INVALID_PARAMETER");

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(TestRoot(path.clone()));
    }));
    let payload = result
        .err()
        .expect("dropping TestRoot must panic on a failed delete");
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .expect("panic payload is a string");
    assert!(
        message.contains(&path),
        "panic message must name the path: {message}"
    );
    assert!(
        message.contains(&code.to_string()),
        "panic message must name the error code: {message}"
    );
}

/// Dropping a failing `TestRoot` while already unwinding logs the delete
/// failure to stderr and returns without aborting the process.
#[test]
fn failed_test_root_drop_while_panicking_logs_without_aborting() {
    let path = format!(r"SOFTWARE\FlexOdbcTests\delete-error-{}", "a".repeat(300));
    if std::env::var_os(PANIC_DROP_ENV).is_some() {
        let _root = TestRoot(path);
        panic!("intentional panic to exercise TestRoot::drop during unwinding");
    }

    let exe = std::env::current_exe().expect("current test executable");
    let output = std::process::Command::new(exe)
        .arg("--exact")
        .arg("failed_test_root_drop_while_panicking_logs_without_aborting")
        .arg("--nocapture")
        .env(PANIC_DROP_ENV, "1")
        .output()
        .expect("run the child test process");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(
        output.status.code(),
        Some(101),
        "the child must exit as a failed test, not abort: {stderr}"
    );
    let expected = format!("failed to delete test registry key {path}: Win32 error 87");
    assert!(
        stderr.contains(&expected),
        "stderr must contain the delete-failure message: {stderr}"
    );
}

#[test]
fn dropping_the_fixture_restores_the_odbc_ini_root() {
    let prior = std::env::var_os(ODBCINI_ROOT_ENV);
    let fixture = build_fixture("user", None, None);
    let injected = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the ODBC.INI root");
    assert!(injected.starts_with(r"SOFTWARE\FlexOdbcTests\"));
    assert_ne!(Some(injected.into()), prior);
    drop(fixture);
    assert_eq!(std::env::var_os(ODBCINI_ROOT_ENV), prior);
}

fn attrs(pairs: &[(&str, &str)]) -> Attributes {
    let mut input = Vec::new();
    for (key, value) in pairs {
        input.extend_from_slice(key.as_bytes());
        input.push(b'=');
        input.extend_from_slice(value.as_bytes());
        input.push(0);
    }
    input.push(0);
    Attributes::parse_ansi(&input).expect("test attributes")
}

fn empty_attributes() -> Attributes {
    Attributes::parse_ansi(&[0, 0]).expect("an empty list")
}

fn write_seed(ini: &OdbcIni, scope: Scope, name: &str, pairs: &[(&str, &str)]) {
    let values: BTreeMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    ini.write_dsn(scope, name, "Seed Driver", &values)
        .expect("seed the registry");
}

fn assert_nothing_written(ini: &OdbcIni) {
    assert!(
        ini.data_sources(Scope::User)
            .expect("user sources")
            .is_empty(),
        "the user scope was written"
    );
    assert!(
        ini.data_sources(Scope::System)
            .expect("system sources")
            .is_empty(),
        "the system scope was written"
    );
}

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

/// A scripted dialog that submits `dsn` with `pairs`.
fn dialog_submit(dsn: &str, pairs: &[(&str, &str)]) -> ScriptedDialog {
    ScriptedDialog::new([DialogOutcome::Submit {
        dsn: Some(dsn.to_owned()),
        values: values(pairs),
    }])
}

#[test]
fn ansi_add_writes_the_headless_layout() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = Attributes::parse_ansi(b"DSN=Sales\0Server=db\0PWD=secret\0\0").unwrap();

    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.driver(), Some("Sample Driver"));
    assert_eq!(entry.get("Server"), Some("db"));
    assert_eq!(entry.get("Port"), Some("1433"));
    assert_eq!(entry.get("Encrypt"), Some("true"));
    assert_eq!(entry.get("Authentication"), Some("sql"));
    assert_eq!(entry.get("PWD"), None);
    assert_eq!(entry.get("DSN"), None);

    let sources = fixture.ini.data_sources(Scope::User).expect("sources");
    assert_eq!(
        sources.get("Sales").map(String::as_str),
        Some("Sample Driver")
    );
}

#[test]
fn duplicate_key_spelling_keeps_the_first_occurrence() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "first"), ("SERVER", "second")]);

    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("first"));
    let server_keys = entry
        .values()
        .filter(|(key, _)| key.eq_ignore_ascii_case("Server"))
        .count();
    assert_eq!(server_keys, 1, "only one Server-family value is persisted");
}

#[test]
fn wide_add_matches_ansi() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let input: Vec<u16> = "DSN=Sales\0Server=d\u{00e4}nn\0PWD=secret\0\0"
        .encode_utf16()
        .collect();
    let attributes = Attributes::parse_wide(&input).expect("wide attributes");

    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("d\u{00e4}nn"));
    assert_eq!(entry.get("Port"), Some("1433"));
    assert_eq!(entry.get("PWD"), None);
}

#[test]
fn add_overwrites_an_existing_dsn_with_a_null_hwnd() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(
        &fixture.ini,
        Scope::User,
        "Sales",
        &[("Server", "old"), ("Port", "1234")],
    );

    let attributes = attrs(&[("DSN", "Sales"), ("Server", "new")]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.driver(), Some("Sample Driver"));
    assert_eq!(entry.get("Server"), Some("new"));
    assert_eq!(
        entry.get("Port"),
        Some("1433"),
        "the old section is replaced"
    );
}

#[test]
fn configure_updates_an_existing_dsn() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let add = attrs(&[("DSN", "Sales"), ("Server", "db")]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &add).expect("add");

    let configure = attrs(&[("DSN", "Sales"), ("Port", "1444")]);
    config_dsn(None, ODBC_CONFIG_DSN, Some("Sample Driver"), &configure).expect("configure");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.driver(), Some("Sample Driver"));
    assert_eq!(entry.get("Server"), Some("db"));
    assert_eq!(entry.get("Port"), Some("1444"));
}

#[test]
fn configure_missing_dsn_fails() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Absent"), ("Server", "db")]);

    let error = config_dsn(None, ODBC_CONFIG_DSN, Some("Sample Driver"), &attributes).unwrap_err();
    assert_eq!(error.installer_code(), ODBC_ERROR_REQUEST_FAILED);
    assert_nothing_written(&fixture.ini);
}

#[test]
fn remove_deletes_section_and_sources() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let add = attrs(&[("DSN", "Sales"), ("Server", "db")]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &add).expect("add");

    let remove = attrs(&[("DSN", "Sales")]);
    config_dsn(None, ODBC_REMOVE_DSN, Some("Sample Driver"), &remove).expect("remove");

    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert!(
        !fixture
            .ini
            .data_sources(Scope::User)
            .expect("sources")
            .contains_key("Sales")
    );
}

#[test]
fn remove_missing_dsn_succeeds() {
    let _fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let remove = attrs(&[("DSN", "Absent")]);

    config_dsn(None, ODBC_REMOVE_DSN, Some("Sample Driver"), &remove).expect("first remove");
    config_dsn(None, ODBC_REMOVE_DSN, Some("Sample Driver"), &remove).expect("second remove");
}

#[test]
fn remove_needs_no_schema() {
    let fixture = setup_fixture("user", None, None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "db")]);

    let remove = attrs(&[("DSN", "Sales")]);
    config_dsn(None, ODBC_REMOVE_DSN, Some("Sample Driver"), &remove).expect("remove");

    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
}

#[test]
fn absent_or_blank_dsn_fails_before_a_dialog() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);

    // An absent name is the request-failed case in every mode.
    for request in [ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN] {
        let error =
            config_dsn(None, request, Some("Sample Driver"), &empty_attributes()).unwrap_err();
        assert_eq!(
            error.installer_code(),
            ODBC_ERROR_REQUEST_FAILED,
            "request {request}"
        );
    }

    // A present blank-only name is invalid, never normalized to absent.
    for value in ["", "   "] {
        let attributes = attrs(&[("DSN", value), ("Server", "db")]);
        for request in [ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN] {
            let error = config_dsn(None, request, Some("Sample Driver"), &attributes).unwrap_err();
            assert_eq!(
                error.installer_code(),
                ODBC_ERROR_INVALID_DSN,
                "request {request}, DSN {value:?}"
            );
        }
    }

    // A non-null HWND is rejected before the dialog opens.
    let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
        dsn: Some("Dialog Named DSN".to_owned()),
        values: BTreeMap::from([("Server".to_owned(), "db".to_owned())]),
    }]);
    for value in ["", "   "] {
        let attributes = attrs(&[("DSN", value), ("Server", "db")]);
        let error = config_dsn_with(
            Some(1234),
            ODBC_ADD_DSN,
            Some("Sample Driver"),
            &attributes,
            Some(&mut dialog),
            None,
        )
        .unwrap_err();
        assert_eq!(
            error.installer_code(),
            ODBC_ERROR_INVALID_DSN,
            "DSN {value:?}"
        );
    }
    assert!(
        dialog.observed().is_empty(),
        "a present blank-only name is rejected before the dialog opens"
    );

    assert_nothing_written(&fixture.ini);
}

#[test]
fn invalid_dsn_name_is_rejected() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let long = "a".repeat(33);

    for name in ["Sales;Prod", long.as_str()] {
        let attributes = attrs(&[("DSN", name), ("Server", "db")]);
        let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();
        assert_eq!(error.installer_code(), ODBC_ERROR_INVALID_DSN, "{name}");
    }
    assert_nothing_written(&fixture.ini);
}

#[test]
fn unsupported_request_values_fail() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);

    for request in [0, 4, 5, 6, 99] {
        let error = config_dsn(None, request, Some("Sample Driver"), &attributes).unwrap_err();
        assert_eq!(
            error.installer_code(),
            ODBC_ERROR_INVALID_REQUEST_TYPE,
            "request {request}"
        );
    }
    assert_nothing_written(&fixture.ini);
}

#[test]
fn flex_odbc_scope_selects_system() {
    let fixture = setup_fixture("both", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[
        ("DSN", "Sales"),
        ("Server", "db"),
        ("FlexOdbcScope", "System"),
    ]);

    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::System, "Sales")
            .expect("read")
            .is_some()
    );
    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert!(
        fixture
            .ini
            .data_sources(Scope::User)
            .expect("sources")
            .is_empty()
    );
}

#[test]
fn explicit_config_mode_wins() {
    for (mode, keyword, expected, unexpected) in [
        ("user", "System", Scope::User, Scope::System),
        ("system", "User", Scope::System, Scope::User),
    ] {
        let fixture = setup_fixture(mode, Some(TEST_SCHEMA), None);
        let attributes = attrs(&[
            ("DSN", "Sales"),
            ("Server", "db"),
            ("FlexOdbcScope", keyword),
        ]);

        config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

        assert!(
            fixture
                .ini
                .read_dsn_in(expected, "Sales")
                .expect("read")
                .is_some(),
            "{mode}"
        );
        assert!(
            fixture
                .ini
                .read_dsn_in(unexpected, "Sales")
                .expect("read")
                .is_none(),
            "{mode}"
        );
    }
}

#[test]
fn invalid_flex_odbc_scope_fails() {
    let fixture = setup_fixture("both", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[
        ("DSN", "Sales"),
        ("Server", "db"),
        ("FlexOdbcScope", "Machine"),
    ]);

    let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();
    assert_eq!(error.installer_code(), ODBC_ERROR_INVALID_KEYWORD_VALUE);
    assert_nothing_written(&fixture.ini);
}

#[test]
fn unknown_attribute_and_driver_key_fail() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);

    for extra in [("Bogus", "x"), ("DRIVER", "flex-odbc")] {
        let attributes = attrs(&[("DSN", "Sales"), ("Server", "db"), extra]);
        let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();
        assert_eq!(
            error.installer_code(),
            ODBC_ERROR_INVALID_KEYWORD_VALUE,
            "{extra:?}"
        );
        assert_nothing_written(&fixture.ini);
    }
}

#[test]
fn secrets_are_never_persisted() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[
        ("DSN", "Sales"),
        ("Server", "db"),
        ("PWD", "secret"),
        ("ApiKey", "top-secret"),
    ]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("PWD"), None);
    assert_eq!(entry.get("ApiKey"), None);

    let without_pwd = setup_fixture("user", Some(SCHEMA_WITHOUT_PWD), None);
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db"), ("PWD", "secret")]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes)
        .expect("an undeclared PWD is accepted and dropped");
    let entry = without_pwd
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("PWD"), None);
}

#[test]
fn provider_ok_cancel_retry_and_rename() {
    let ok = setup_fixture("user", Some(TEST_SCHEMA), Some("ok"));
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("ok add");
    assert!(
        ok.ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );

    let cancel = setup_fixture("user", Some(TEST_SCHEMA), Some("cancel"));
    let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();
    assert_eq!(error.installer_code(), ODBC_ERROR_USER_CANCELED);
    assert_nothing_written(&cancel.ini);

    let retry = setup_fixture("user", Some(TEST_SCHEMA), Some("invalid-first"));
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("retry add");
    let entry = retry
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("__invalid"), None);

    let rename = setup_fixture("user", Some(TEST_SCHEMA), Some("rename"));
    config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).expect("rename add");
    assert!(
        rename
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some(),
        "a supplied add name is pinned against a provider rename"
    );
    assert!(
        rename
            .ini
            .read_dsn_in(Scope::User, "Sales-new")
            .expect("read")
            .is_none()
    );

    let configure = setup_fixture("user", Some(TEST_SCHEMA), Some("rename"));
    write_seed(
        &configure.ini,
        Scope::User,
        "Original",
        &[("Server", "old")],
    );
    let attributes = attrs(&[("DSN", "Original"), ("Server", "new")]);
    config_dsn(None, ODBC_CONFIG_DSN, Some("Sample Driver"), &attributes)
        .expect("configure keeps the name");
    assert!(
        configure
            .ini
            .read_dsn_in(Scope::User, "Original-new")
            .expect("read")
            .is_none()
    );
    assert_eq!(
        configure
            .ini
            .read_dsn_in(Scope::User, "Original")
            .expect("read")
            .expect("present")
            .get("Server"),
        Some("new")
    );
}

#[test]
fn malformed_list_is_an_invalid_keyword_value() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = b"DSN=Sales\0Server\0\0";
    let driver = b"Sample Driver\0";

    // SAFETY: both buffers are NUL-terminated and outlive the call.
    let result = unsafe {
        flex_odbc_setup::ffi::ConfigDSN(
            std::ptr::null_mut(),
            ODBC_ADD_DSN,
            driver.as_ptr(),
            attributes.as_ptr(),
        )
    };
    assert_eq!(result, 0);

    type InstallerError = unsafe extern "system" fn(u16, *mut u32, *mut u8, i16, *mut i16) -> i16;
    // SAFETY: loading a system DLL and resolving a documented symbol.
    let library = unsafe { libloading::Library::new("odbccp32.dll") }.expect("odbccp32.dll");
    // SAFETY: `SQLInstallerError` has the documented installer ABI.
    let installer_error: libloading::Symbol<'_, InstallerError> =
        unsafe { library.get(b"SQLInstallerError\0") }.expect("SQLInstallerError");

    let mut code = 0u32;
    let mut buffer = [0u8; 256];
    let mut length: i16 = 0;
    // SAFETY: the output pointers are valid for the call.
    let result = unsafe {
        installer_error(
            1,
            &mut code,
            buffer.as_mut_ptr(),
            buffer.len() as i16,
            &mut length,
        )
    };
    assert_eq!(result, 0, "SQLInstallerError did not return SQL_SUCCESS");
    assert_eq!(code, ODBC_ERROR_INVALID_KEYWORD_VALUE);
    assert_nothing_written(&fixture.ini);
}

#[test]
fn dialog_submit_writes_the_dialog_values() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = empty_attributes();
    let mut dialog = dialog_submit("Sales", &[("Server", "dialog"), ("Port", "2222")]);
    let mut confirm = ScriptedConfirm::new([]);

    config_dsn_with(
        Some(1234),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("dialog"));
    assert_eq!(entry.get("Port"), Some("2222"));
    assert_eq!(entry.get("Encrypt"), Some("true"));
    assert_eq!(entry.get("Authentication"), Some("sql"));
    assert_eq!(entry.get("Timeout"), Some("30"));
    assert!(confirm.observed().is_empty());

    let observed = dialog.observed();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].mode, Mode::Add);
    assert_eq!(
        observed[0].policy.name_field,
        NameField::Editable,
        "an add without a supplied name lets the dialog name the DSN"
    );
    assert_eq!(
        observed[0].values.get("Encrypt").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        observed[0].values.get("Port").map(String::as_str),
        Some("1433")
    );
    assert!(observed[0].secret_keys.iter().any(|key| key == "PWD"));
    assert!(observed[0].secret_keys.iter().any(|key| key == "ApiKey"));
}

#[test]
fn dialog_submit_cannot_rename_an_add_that_supplied_a_name() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Supplied")]);
    let mut dialog = dialog_submit("Other", &[("Server", "db")]);
    let mut confirm = ScriptedConfirm::new([]);

    config_dsn_with(
        Some(1234),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    let observed = dialog.observed();
    assert_eq!(observed.len(), 1);
    assert_eq!(
        observed[0].policy.name_field,
        NameField::ReadOnly,
        "a supplied add name is displayed read-only"
    );
    assert_eq!(observed[0].dsn.as_deref(), Some("Supplied"));

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Supplied")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("db"));
    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Other")
            .expect("read")
            .is_none(),
        "the dialog-submitted name is ignored"
    );
}

#[test]
fn dialog_cancel_writes_nothing_and_does_not_confirm() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = ScriptedDialog::new([DialogOutcome::Cancel]);
    let mut confirm = ScriptedConfirm::new([true]);

    let error = config_dsn_with(
        Some(1234),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_USER_CANCELED);
    assert_nothing_written(&fixture.ini);
    assert!(confirm.observed().is_empty());
}

#[test]
fn add_over_an_existing_dsn_confirms_overwrite() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "old")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "new")]);
    let mut confirm = ScriptedConfirm::new([true]);

    config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("new"));
    assert_eq!(confirm.observed().len(), 1);
    assert_eq!(
        confirm.observed()[0],
        (Confirmation::Overwrite, "Sales".to_owned())
    );
}

#[test]
fn add_over_an_existing_dsn_declined_keeps_the_original() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "old")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "new")]);
    let mut confirm = ScriptedConfirm::new([false]);

    let error = config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_USER_CANCELED);
    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("old"));
    assert_eq!(confirm.observed().len(), 1);
}

#[test]
fn add_of_a_new_name_does_not_confirm() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "db")]);
    let mut confirm = ScriptedConfirm::new([]);

    config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    assert!(confirm.observed().is_empty());
    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );
}

#[test]
fn configure_with_a_dialog_does_not_confirm() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "old")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "new")]);
    let mut confirm = ScriptedConfirm::new([false]);

    config_dsn_with(
        Some(7),
        ODBC_CONFIG_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("configure");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("new"));
    assert!(confirm.observed().is_empty());
}

#[test]
fn remove_confirms_before_deleting() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "db")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut confirm = ScriptedConfirm::new([true]);

    config_dsn_with(
        Some(7),
        ODBC_REMOVE_DSN,
        Some("Sample Driver"),
        &attributes,
        None,
        Some(&mut confirm),
    )
    .expect("remove");

    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_none()
    );
    assert_eq!(confirm.observed().len(), 1);
    assert_eq!(
        confirm.observed()[0],
        (Confirmation::Remove, "Sales".to_owned())
    );
}

#[test]
fn remove_declined_keeps_the_dsn() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "db")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut confirm = ScriptedConfirm::new([false]);

    let error = config_dsn_with(
        Some(7),
        ODBC_REMOVE_DSN,
        Some("Sample Driver"),
        &attributes,
        None,
        Some(&mut confirm),
    )
    .unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_USER_CANCELED);
    assert!(
        fixture
            .ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .is_some()
    );
    assert_eq!(confirm.observed().len(), 1);
}

#[test]
fn remove_of_a_missing_dsn_does_not_confirm() {
    let _fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Absent")]);
    let mut confirm = ScriptedConfirm::new([false]);

    config_dsn_with(
        Some(7),
        ODBC_REMOVE_DSN,
        Some("Sample Driver"),
        &attributes,
        None,
        Some(&mut confirm),
    )
    .expect("remove");

    assert!(confirm.observed().is_empty());
}

#[test]
fn dialog_secrets_are_not_persisted() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
        dsn: Some("Sales".to_owned()),
        values: values(&[
            ("Server", "db"),
            ("PWD", "secret"),
            ("ApiKey", "top-secret"),
        ]),
    }]);
    let mut confirm = ScriptedConfirm::new([]);

    config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("db"));
    assert_eq!(entry.get("PWD"), None);
    assert_eq!(entry.get("ApiKey"), None);
}

#[test]
fn dialog_submit_with_a_missing_required_field_is_revalidated() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[]);
    let mut confirm = ScriptedConfirm::new([true]);

    let error = config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_INVALID_KEYWORD_VALUE);
    assert_nothing_written(&fixture.ini);
}

#[test]
fn provider_runs_with_the_decimal_hwnd_and_not_the_dialog() {
    let fixture = build_fixture(
        "user",
        Some(TEST_SCHEMA),
        Some("--mode ok --expect-hwnd 1234"),
    );
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);
    let mut dialog = ScriptedDialog::new([DialogOutcome::Cancel]);
    let mut confirm = ScriptedConfirm::new([true]);

    config_dsn_with(
        Some(1234),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("provider add");

    assert!(
        dialog.observed().is_empty(),
        "the generic dialog must not run"
    );
    assert!(confirm.observed().is_empty());
    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("db"));
    assert_eq!(entry.get("Port"), Some("1433"));
}

#[test]
fn provider_cancel_with_an_hwnd_writes_nothing() {
    let fixture = build_fixture(
        "user",
        Some(TEST_SCHEMA),
        Some("--mode cancel --expect-hwnd 1234"),
    );
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);

    let error = config_dsn_with(
        Some(1234),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        None,
        None,
    )
    .unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_USER_CANCELED);
    assert_nothing_written(&fixture.ini);
}

#[test]
fn null_hwnd_never_confirms_even_with_a_confirmer() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    write_seed(&fixture.ini, Scope::User, "Sales", &[("Server", "old")]);
    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "new")]);
    let mut confirm = ScriptedConfirm::new([false]);

    config_dsn_with(
        None,
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("the null HWND overwrite is silent");

    let entry = fixture
        .ini
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    assert_eq!(entry.get("Server"), Some("new"));
    assert_eq!(dialog.observed().len(), 1);
    assert!(confirm.observed().is_empty());
}

#[test]
fn opening_a_dialog_spawns_no_sidecar() {
    let config = flex_odbc_test_harness::SidecarConfig::new(Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let schema = config.dir().join("setup-schema.json");
    std::fs::write(&schema, TEST_SCHEMA).expect("write the setup schema");
    config.set_setup(Some(&schema), None);

    let _mode = EnvGuard::new();
    _mode.set(CONFIG_MODE_ENV, "user");
    let root = TestRoot::new();
    let _root_guard = EnvGuard::new();
    _root_guard.set(ODBCINI_ROOT_ENV, &root.0);

    let attributes = attrs(&[("DSN", "Sales")]);
    let mut dialog = dialog_submit("Sales", &[("Server", "db")]);
    let mut confirm = ScriptedConfirm::new([]);

    config_dsn_with(
        Some(7),
        ODBC_ADD_DSN,
        Some("Sample Driver"),
        &attributes,
        Some(&mut dialog),
        Some(&mut confirm),
    )
    .expect("add");

    assert!(
        !config.reported().contains("request "),
        "the setup dialog contacted the sidecar: {:?}",
        config.reported()
    );
}

#[test]
fn provider_requests_carry_the_test_flag_for_every_dialog_mode() {
    let _fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let config = flex_odbc::config::DriverConfig::load()
        .expect("driver config")
        .config;
    let engine = SetupEngine::from_config("Sample Driver", &config).expect("engine");

    for (mode, required_only) in [
        (Mode::Add, true),
        (Mode::Configure, false),
        (Mode::ConnectPrompt, true),
    ] {
        let request = engine
            .provider_request(
                mode,
                Some("Sales"),
                Scope::User,
                Some("42"),
                &BTreeMap::new(),
                None,
                required_only,
                &[],
            )
            .expect("a dialog-mode request");
        assert!(request.flags.test, "{mode:?}");
        assert_eq!(request.flags.required_only, required_only, "{mode:?}");
    }

    assert!(
        engine
            .provider_request(
                Mode::Remove,
                Some("Sales"),
                Scope::User,
                None,
                &BTreeMap::new(),
                None,
                false,
                &[],
            )
            .is_none(),
        "remove is host-owned and sends no provider request"
    );
}

/// A unique path under the process temp directory; the caller removes it.
fn temp_path(tag: &str) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "flex-odbc-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// The number of times the stub provider was invoked.
fn invocations(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

#[test]
fn provider_enumerate_round_trip_cap_is_installer_error_for_configdsn() {
    let log = temp_path("configdsn-enumerate-log");
    let provider = format!(
        "--mode enumerate-forever --invocation-log \"{}\"",
        log.display()
    );
    let fixture = build_fixture("user", Some(TEST_SCHEMA), Some(&provider));
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);

    let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_DRIVER_SPECIFIC);
    assert_eq!(
        invocations(&log),
        9,
        "eight round trips service the provider, the ninth fails ConfigDSN"
    );
    assert_nothing_written(&fixture.ini);
    drop(std::fs::remove_file(&log));
}

#[test]
fn provider_enumerate_without_a_scope_is_installer_error() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), Some("enumerate-no-scope"));
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);

    let error = config_dsn(None, ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();

    assert_eq!(error.installer_code(), ODBC_ERROR_DRIVER_SPECIFIC);
    assert_nothing_written(&fixture.ini);
}
