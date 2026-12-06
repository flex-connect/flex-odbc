//! SDK conformance: the headless `ConfigDSN` path.
//!
//! Every test drives `flex_odbc_setup::config_dsn::config_dsn` (the safe path
//! behind the exports) against an injected `ODBC.INI` root and the stub setup
//! provider, so no test touches a real DSN.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};

use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc_setup::attributes::Attributes;
use flex_odbc_setup::config_dsn::{ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN, config_dsn};
use flex_odbc_setup::installer::{
    ODBC_ERROR_INVALID_DSN, ODBC_ERROR_INVALID_KEYWORD_VALUE, ODBC_ERROR_INVALID_REQUEST_TYPE,
    ODBC_ERROR_REQUEST_FAILED, ODBC_ERROR_USER_CANCELED,
};

const STUB: &str = env!("CARGO_BIN_EXE_flex-odbc-stub-provider");
const CONFIG_MODE_ENV: &str = "FLEX_ODBC_CONFIG_MODE";
const CONFIG_ENV: &str = "FLEX_ODBC_CONFIG";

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

/// Sets an environment variable and restores the previous value on drop.
struct EnvGuard {
    name: &'static str,
    previous: Option<OsString>,
}

impl EnvGuard {
    fn set(name: &'static str, value: &str) -> Self {
        let previous = std::env::var_os(name);
        // SAFETY: setup tests run serially (--test-threads=1).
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
        let _ = platform_registry::delete(platform_registry::Root::CurrentUser, &self.0);
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    _root: TestRoot,
    _config: EnvGuard,
    _mode: EnvGuard,
    _root_guard: EnvGuard,
    ini: OdbcIni,
}

/// Build a driver configuration in a temp directory and point the host at it.
fn setup_fixture(mode: &str, schema: Option<&str>, provider: Option<&str>) -> Fixture {
    let dir = tempfile::tempdir().expect("a temp directory");
    let mut properties = String::from(
        "implementation.cmd=C:\\unused\\sidecar.exe\n\
         protocol.type=protobuf\n\
         ipc.mode=pipe\n",
    );
    if let Some(text) = schema {
        let path = dir.path().join("setup-schema.json");
        std::fs::write(&path, text).expect("write the setup schema");
        properties.push_str(&format!("setup.schema={}\n", path.display()));
    }
    if let Some(provider) = provider {
        properties.push_str(&format!("setup.provider=\"{STUB}\" --mode {provider}\n"));
    }
    let config = dir.path().join("driver.properties");
    std::fs::write(&config, properties).expect("write driver.properties");

    let config_guard = EnvGuard::set(CONFIG_ENV, &config.to_string_lossy());
    let mode_guard = EnvGuard::set(CONFIG_MODE_ENV, mode);
    let root = TestRoot::new();
    let root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);
    let ini = OdbcIni::from_env();

    Fixture {
        _dir: dir,
        _root: root,
        _config: config_guard,
        _mode: mode_guard,
        _root_guard: root_guard,
        ini,
    }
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
fn missing_or_blank_dsn_fails_for_every_request() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    for request in [ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN] {
        for attributes in [
            empty_attributes(),
            attrs(&[("DSN", "")]),
            attrs(&[("DSN", "   ")]),
        ] {
            let error = config_dsn(None, request, Some("Sample Driver"), &attributes).unwrap_err();
            assert_eq!(
                error.installer_code(),
                ODBC_ERROR_REQUEST_FAILED,
                "request {request}"
            );
        }
    }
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
fn non_null_hwnd_fails_without_a_dialog() {
    let fixture = setup_fixture("user", Some(TEST_SCHEMA), None);
    let attributes = attrs(&[("DSN", "Sales"), ("Server", "db")]);

    let error = config_dsn(Some(1), ODBC_ADD_DSN, Some("Sample Driver"), &attributes).unwrap_err();
    assert_eq!(error.installer_code(), ODBC_ERROR_REQUEST_FAILED);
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
            .read_dsn_in(Scope::User, "Sales-new")
            .expect("read")
            .is_some()
    );
    assert!(
        rename
            .ini
            .read_dsn_in(Scope::User, "Sales")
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
