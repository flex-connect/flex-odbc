// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLDriverConnect` completion modes and prompting.
//!
//! Every test drives the linked SDK against the mock sidecar through a temporary
//! `HKCU` driver key that carries an optional setup schema and provider. The
//! built-in dialog is replaced by the `ScriptedDialog` test seam, so no window
//! is ever created. `FLEX_ODBC_ODBCINI_ROOT` keeps DSNs out of the real
//! registry. One test per expectation in
//! `docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use flex_odbc::config::DriverConfig;
use flex_odbc::odbc::auth::{
    ScriptedBrowser, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter, ScriptedTransport,
    clear_token_cache, install_scripted_browser, install_scripted_device_code_clock,
    install_scripted_device_code_presenter, install_scripted_transport, take_scripted_browser,
    take_scripted_device_code_clock, take_scripted_device_code_presenter, take_scripted_transport,
};
use flex_odbc::platform::registry as platform_registry;
use flex_odbc::setup_engine::dialog::DialogModel;
use flex_odbc::setup_engine::engine::{
    DialogOutcome, Mode, ScriptedDialog, SetupEngine, install_scripted_dialog, take_scripted_dialog,
};
use flex_odbc::setup_engine::provider::{SetupFlags, set_provider_timeout_override};
use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const STUB: &str = env!("CARGO_BIN_EXE_flex-odbc-stub-provider");
const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

const SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433},
      {"key": "PWD", "label": "Password", "type": "password"}
    ]
  }, {
    "name": "Advanced",
    "properties": [
      {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
      {"key": "Timeout", "label": "Timeout", "type": "int", "default": 30}
    ]
  }]
}"#;

const REQUIRED_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "required": true},
      {"key": "Database", "label": "Database", "type": "string"}
    ]
  }]
}"#;

/// ADR 0039 password-capable schema: required Server, optional UID and PWD,
/// plus unrelated defaults that must stay disabled under COMPLETE_REQUIRED.
const PASSWORD_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "UID", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password"}
    ]
  }, {
    "name": "Advanced",
    "properties": [
      {"key": "Port", "label": "Port", "type": "int", "default": 1433},
      {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
      {"key": "Timeout", "label": "Timeout", "type": "int", "default": 30}
    ]
  }]
}"#;

/// Valid schema with no `PWD` property: a `28000` retry never prompts.
const NO_PWD_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "UID", "label": "User", "type": "string"}
    ]
  }]
}"#;

/// Schema whose password is required: NOPROMPT with UID and no PWD is 08001.
const REQUIRED_PWD_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "UID", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password", "required": true}
    ]
  }]
}"#;

/// Declared user property with non-canonical spelling: the missing-UID prompt
/// keeps the schema's own key in `editable_keys`.
const MIXED_CASE_USER_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Uid", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password"}
    ]
  }]
}"#;

/// Schema with a password default: a default-only PWD never triggers the
/// missing-UID prompt because the trigger inspects the forwarded string.
const DEFAULT_PWD_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "UID", "label": "User", "type": "string"},
      {"key": "PWD", "label": "Password", "type": "password", "default": "schema-default-pw"}
    ]
  }]
}"#;

const THUMBPRINT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A unique `HKCU\SOFTWARE\FlexOdbcTests\driver-connect-prompt-...` tree.
struct TestRoot(String);

impl TestRoot {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(format!(
            r"SOFTWARE\FlexOdbcTests\driver-connect-prompt-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn path(&self) -> &str {
        &self.0
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        platform_registry::delete(platform_registry::Root::CurrentUser, &self.0).unwrap_or(());
    }
}

/// Clears the provider timeout override when the fixture is dropped.
struct TimeoutGuard;

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        set_provider_timeout_override(0);
    }
}

enum SchemaSpec<'a> {
    None,
    Valid(&'a str),
    Missing,
    Invalid,
}

/// A mock sidecar plus an optional setup schema and provider.
struct Fixture {
    _root_guard: EnvGuard,
    sidecar: SidecarConfig,
    _root: TestRoot,
    _timeout: TimeoutGuard,
}

impl Fixture {
    // The schema spec is a small Copy enum; taking it by value keeps the test
    // fixture constructor ergonomic.
    #[allow(clippy::needless_pass_by_value)]
    fn new(schema: SchemaSpec<'_>, provider: Option<&str>) -> Self {
        let sidecar = SidecarConfig::new(Path::new(MOCK));
        let directory = sidecar.dir();
        let schema_path = match schema {
            SchemaSpec::None => None,
            SchemaSpec::Valid(text) => {
                let path = directory.join("setup-schema.json");
                std::fs::write(&path, text).expect("write the setup schema");
                Some(path)
            }
            SchemaSpec::Missing => Some(directory.join("absent-schema.json")),
            SchemaSpec::Invalid => {
                let path = directory.join("setup-schema.json");
                std::fs::write(&path, "{not json").expect("write the invalid schema");
                Some(path)
            }
        };
        let provider = provider.map(|arguments| format!("\"{STUB}\" {arguments}"));
        sidecar.set_setup(schema_path.as_deref(), provider.as_deref());

        let root = TestRoot::new();
        let root_guard = EnvGuard::new();
        root_guard.set(ODBCINI_ROOT_ENV, root.path());
        set_provider_timeout_override(0);
        let _ = take_scripted_dialog();
        Self {
            sidecar,
            _root: root,
            _root_guard: root_guard,
            _timeout: TimeoutGuard,
        }
    }

    fn ini(&self) -> OdbcIni {
        OdbcIni::from_env()
    }

    fn report(&self) -> String {
        self.sidecar.reported()
    }

    fn sent_connect(&self) -> bool {
        self.report().lines().any(|line| line == "request connect")
    }
}

#[test]
fn dropping_the_fixture_restores_the_odbc_ini_root() {
    let prior = std::env::var_os(ODBCINI_ROOT_ENV);
    let fixture = Fixture::new(SchemaSpec::None, None);
    let injected = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the ODBC.INI root");
    assert!(injected.starts_with(r"SOFTWARE\FlexOdbcTests\"));
    assert_ne!(Some(injected.into()), prior);
    drop(fixture);
    assert_eq!(std::env::var_os(ODBCINI_ROOT_ENV), prior);
}

fn seed(ini: &OdbcIni, name: &str, pairs: &[(&str, &str)]) {
    let values = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    ini.write_dsn(Scope::User, name, "flex-odbc", &values)
        .expect("seed the DSN");
}

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn submit(pairs: &[(&str, &str)]) -> DialogOutcome {
    DialogOutcome::Submit {
        dsn: None,
        values: values(pairs),
    }
}

fn install(responses: impl IntoIterator<Item = DialogOutcome>) {
    install_scripted_dialog(ScriptedDialog::new(responses));
}

fn take_dialog() -> ScriptedDialog {
    take_scripted_dialog().expect("a scripted dialog was installed")
}

fn window(handle: usize) -> SQLHWND {
    handle as SQLHWND
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    // SAFETY: both handles are live.
    unsafe {
        assert_eq!(SQLFreeHandle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(SQLFreeHandle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

fn free_dbc(dbc: SQLHDBC) {
    // SAFETY: the handle is live.
    unsafe { assert_eq!(SQLFreeHandle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS) };
}

fn free_env(env: SQLHENV) {
    // SAFETY: the handle is live and has no allocated connections.
    unsafe { assert_eq!(SQLFreeHandle(SQL_HANDLE_ENV, env), SQL_SUCCESS) };
}

fn connect_ansi(
    dbc: SQLHDBC,
    handle: SQLHWND,
    input: &str,
    out: &mut [u8],
    completion: SQLUSMALLINT,
) -> (SQLRETURN, SQLSMALLINT) {
    let mut text = input.as_bytes().to_vec();
    text.push(0);
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the text is NUL-terminated and `out` is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            handle,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            completion,
        )
    };
    (return_code, length)
}

fn connect_wide(
    dbc: SQLHDBC,
    handle: SQLHWND,
    input: &str,
    out: &mut [SQLWCHAR],
    completion: SQLUSMALLINT,
) -> (SQLRETURN, SQLSMALLINT) {
    let mut text: Vec<SQLWCHAR> = input.encode_utf16().chain(Some(0)).collect();
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the text is NUL-terminated and `out` is writable for its length.
    let return_code = unsafe {
        SQLDriverConnectW(
            dbc,
            handle,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            completion,
        )
    };
    (return_code, length)
}

fn diag_state(dbc: SQLHDBC) -> String {
    let (_, state) = get_diag_rec(SQL_HANDLE_DBC, dbc, 1);
    state.expect("a diagnostic record")
}

fn diag_count(dbc: SQLHDBC) -> i32 {
    get_diag_field(SQL_HANDLE_DBC, dbc).1
}

fn text(out: &[u8]) -> String {
    let end = out.iter().position(|byte| *byte == 0).unwrap_or(out.len());
    String::from_utf8_lossy(&out[..end]).into_owned()
}

fn wide_text(out: &[SQLWCHAR]) -> String {
    let end = out.iter().position(|unit| *unit == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..end])
}

fn expect_state(dbc: SQLHDBC, expected: &str) {
    assert_eq!(
        diag_state(dbc),
        expected,
        "diagnostics: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn assert_null_window_im008(dbc: SQLHDBC, completion: SQLUSMALLINT, wide: bool) {
    let mut out = [0u8; 64];
    let mut out_wide = [0u16; 64];
    let (return_code, length) = if wide {
        connect_wide(
            dbc,
            std::ptr::null_mut(),
            "Server=db;",
            &mut out_wide,
            completion,
        )
    } else {
        connect_ansi(
            dbc,
            std::ptr::null_mut(),
            "Server=db;",
            &mut out,
            completion,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    assert_eq!(length, 0);
    expect_state(dbc, "IM008");
}

// -------------------------------------------------------------------------
// Matrix and null HWND
// -------------------------------------------------------------------------

#[test]
fn driver_connect_noprompt_never_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode exit-3"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    assert!(take_dialog().observed().is_empty());
    assert!(fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_noprompt_missing_required_08001_names_keys() {
    let fixture = Fixture::new(SchemaSpec::Valid(REQUIRED_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];

    let (return_code, _) =
        connect_ansi(dbc, std::ptr::null_mut(), "", &mut out, SQL_DRIVER_NOPROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    let message = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(message.contains("Server, Port"), "{message}");
    assert!(
        out.iter().all(|byte| *byte == 0xAA),
        "the output was written"
    );
    assert!(!fixture.sent_connect(), "a connect request was sent");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_noprompt_unknown_dsn_forwards_unchanged() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "DSN=Absent;Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        fixture
            .report()
            .lines()
            .any(|line| line == "DSN=Absent;Server=db;"),
        "the raw input was not forwarded"
    );
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_connects_when_no_required_missing() {
    {
        let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0u8; 256];
        let (return_code, _) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );
        assert_eq!(return_code, SQL_SUCCESS);
        assert!(take_dialog().observed().is_empty());
        free_pair(env, dbc);
    }
    {
        let _fixture = Fixture::new(SchemaSpec::None, None);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0u8; 256];
        let (return_code, _) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );
        assert_eq!(return_code, SQL_SUCCESS);
        assert!(take_dialog().observed().is_empty());
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_complete_prompts_when_required_missing() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Port=1234;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert_eq!(dialog.observed()[0].mode, Mode::ConnectPrompt);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_unknown_dsn_without_schema_connects() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Absent;Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    assert!(take_dialog().observed().is_empty());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_required_connects_when_no_required_missing() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE_REQUIRED,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    assert!(take_dialog().observed().is_empty());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_required_prompts_with_non_required_disabled() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Port=9999;",
        &mut out,
        SQL_DRIVER_COMPLETE_REQUIRED,
    );
    assert_eq!(return_code, SQL_SUCCESS);

    let dialog = take_dialog();
    let plan = dialog.observed()[0].clone();
    assert!(plan.required_only);
    let model = DialogModel::new(&plan);
    let fields: Vec<_> = model
        .tabs()
        .into_iter()
        .flat_map(|tab| tab.fields)
        .collect();
    let field = |key: &str| fields.iter().find(|field| field.key == key).expect(key);
    assert!(!field("Server").disabled, "a required field was disabled");
    assert!(field("Port").disabled);
    assert!(field("PWD").disabled);
    assert!(field("Encrypt").disabled);
    assert!(field("Timeout").disabled);
    assert_eq!(field("Port").text, "9999", "required prefill was lost");

    let config = DriverConfig::load().expect("config").config;
    let engine = SetupEngine::from_config("flex-odbc", &config).expect("engine");
    let request = engine
        .provider_request(
            Mode::ConnectPrompt,
            None,
            Scope::User,
            Some("1234"),
            &BTreeMap::new(),
            None,
            true,
            &[],
        )
        .expect("request");
    assert!(request.flags.required_only);

    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_always_prompts_even_when_complete() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Port", "1111")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "dialog")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;Server=explicit;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    let dialog = take_dialog();
    let plan = &dialog.observed()[0];
    assert_eq!(
        plan.values.get("Server").map(String::as_str),
        Some("explicit")
    );
    assert_eq!(plan.values.get("Port").map(String::as_str), Some("1111"));
    assert_eq!(plan.values.get("Encrypt").map(String::as_str), Some("true"));
    assert_eq!(plan.values.get("Timeout").map(String::as_str), Some("30"));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_terminal_connect_still_spawns_and_connects() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Absent;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    free_pair(env, dbc);
    let report = fixture.report();
    assert!(
        report.lines().any(|line| line == "request connect"),
        "the terminal Connect did not reach the sidecar: {report}"
    );
    assert_eq!(
        report
            .lines()
            .filter(|line| *line == "request alloc_env")
            .count(),
        1,
        "the prompt spawned more than one sidecar: {report}"
    );
    assert!(report.lines().any(|line| line == "request free_connect"));
    assert!(report.lines().any(|line| line == "request free_env"));
}

#[test]
fn driver_connect_prompt_unknown_dsn_uses_driver_identity() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Absent;DRIVER=Custom Driver;Server=db;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    let dialog = take_dialog();
    let plan = &dialog.observed()[0];
    assert_eq!(plan.driver, "Custom Driver");
    assert_eq!(plan.values.get("Port").map(String::as_str), Some("1433"));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_COMPLETE, false);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_required_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_COMPLETE_REQUIRED, false);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_PROMPT, false);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_complete_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_COMPLETE, true);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_complete_required_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_COMPLETE_REQUIRED, true);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_prompt_null_window_im008() {
    let _fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_null_window_im008(dbc, SQL_DRIVER_PROMPT, true);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_invalid_completion_hy110() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];

    let (return_code, _) = connect_ansi(dbc, std::ptr::null_mut(), "Server=db;", &mut out, 4);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "HY110");
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_invalid_completion_hy110() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAAAu16; 64];

    let (return_code, _) = connect_wide(dbc, std::ptr::null_mut(), "Server=db;", &mut out, 4);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "HY110");
    assert!(out.iter().all(|unit| *unit == 0xAAAA));
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

// -------------------------------------------------------------------------
// Prompt path, cancel, and diagnostics
// -------------------------------------------------------------------------

#[test]
fn driver_connect_prompt_provider_configured_used() {
    let _fixture = Fixture::new(
        SchemaSpec::Valid(SCHEMA),
        Some("--mode ok --expect-hwnd 1234"),
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 256];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(take_dialog().observed().is_empty(), "the dialog ran");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_builtin_dialog_used_when_no_provider() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(take_dialog().observed().len(), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_provider_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode cancel"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(diag_count(dbc), 0);
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_dialog_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(diag_count(dbc), 0);
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_prompt_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAAAu16; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text: Vec<u16> = "Server=db;\0".encode_utf16().collect();
        SQLDriverConnectW(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|unit| *unit == 0xAAAA));
    assert_eq!(diag_count(dbc), 0);
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_without_schema_im008() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_schema_io_error_im008() {
    let fixture = Fixture::new(SchemaSpec::Missing, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_schema_parse_error_im008() {
    let fixture = Fixture::new(SchemaSpec::Invalid, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_provider_crash_im008() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode exit-3"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_provider_malformed_im008() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode malformed"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_provider_timeout_im008() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode slow"));
    set_provider_timeout_override(50);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_provider_contract_error_im008() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode wrong-contract"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM008");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_validation_retry_exhausted_08001() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode always-invalid"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_registry_read_error_08001() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    // A key component longer than the registry's limit makes the read fail
    // instead of returning a missing key.
    let invalid_root = "a".repeat(300);
    let bad_root = EnvGuard::new();
    bad_root.set(ODBCINI_ROOT_ENV, &invalid_root);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 64];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Failing;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    assert!(!_fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_no_sidecar_spawn() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let pid = fixture.sidecar.read_pid();
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 64];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(
        fixture.sidecar.read_pid(),
        pid,
        "the prompt spawned a sidecar"
    );
    assert!(!fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_engine_loaded_lazily() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode exit-3"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    assert!(take_dialog().observed().is_empty());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_sidecar_rejection_does_not_reprompt() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    fixture.sidecar.set_mode("fail");
    let state = EnvGuard::new();
    state.set("MOCK_SIDECAR_SQLSTATE", "08001");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Port=1234;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    assert_eq!(take_dialog().observed().len(), 1, "the dialog re-ran");
    assert_eq!(
        fixture
            .report()
            .lines()
            .filter(|line| *line == "request connect")
            .count(),
        1,
        "the connect request was not exactly once"
    );
    free_pair(env, dbc);
}

// -------------------------------------------------------------------------
// Completed OutConnectionString and wide form
// -------------------------------------------------------------------------

#[test]
fn driver_connect_prompt_completed_string_merge_order_and_quoting() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[
            ("Server", "dsn-server"),
            ("Port", "1111"),
            ("Region", "west"),
        ],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "dialog;value"), ("PWD", "secret")])]);
    let mut out = [0u8; 512];

    let (return_code, length) = connect_ansi(
        dbc,
        window(1234),
        "dsn=Sales;Server=explicit;uid=app;Encrypt=false;Custom={a;b};",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    let expected = "DSN=Sales;DRIVER=flex-odbc;Server={dialog;value};UID=app;Encrypt=true;Custom={a;b};Port=1433;Region=west;PWD=secret;Timeout=30;";
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(text(&out), expected);
    assert_eq!(length, expected.len() as SQLSMALLINT);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_pwd_only_when_entered() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc_without = alloc_connect(env);
    let dbc_with = alloc_connect(env);
    install([
        submit(&[("Server", "db")]),
        submit(&[("Server", "db"), ("PWD", "secret")]),
    ]);
    let mut out_without = [0u8; 256];
    let mut out_with = [0u8; 256];

    let (first, _) = connect_ansi(
        dbc_without,
        window(1234),
        "Server=db;",
        &mut out_without,
        SQL_DRIVER_PROMPT,
    );
    let (second, _) = connect_ansi(
        dbc_with,
        window(1234),
        "Server=db;UID=user;",
        &mut out_with,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!((first, second), (SQL_SUCCESS, SQL_SUCCESS));
    assert!(!text(&out_without).contains("PWD="));
    assert!(text(&out_with).contains("PWD=secret;"));
    free_dbc(dbc_without);
    free_dbc(dbc_with);
    free_env(env);
}

#[test]
fn driver_connect_prompt_does_not_persist() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Port", "1111")],
    );
    let before: Vec<(String, String)> = fixture
        .ini()
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present")
        .values()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let sources_before = fixture.ini().data_sources(Scope::User).expect("sources");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "dialog"), ("PWD", "secret")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;UID=user;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(return_code, SQL_SUCCESS);
    let entry = fixture
        .ini()
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    let after: Vec<(String, String)> = entry
        .values()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    assert_eq!(before, after, "the prompt changed the registry entry");
    assert_eq!(
        fixture.ini().data_sources(Scope::User).expect("sources"),
        sources_before
    );
    assert_eq!(entry.get("PWD"), None);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_truncation_01004() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0xAAu8; 8];

    let (return_code, length) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_state(dbc, "01004");
    assert_eq!(&out[..7], b"Server=");
    assert_eq!(out[7], 0);
    assert_eq!(length, 44);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_null_output_length_only() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut length: SQLSMALLINT = 0;

    let return_code = unsafe {
        let mut text = b"Server=db;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };

    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(length, 44);
    assert_eq!(diag_count(dbc), 0);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_w_mirrors_ansi() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc_ansi = alloc_connect(env);
    let dbc_wide = alloc_connect(env);
    install([submit(&[("Server", "db")]), submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];
    let mut out_wide = [0u16; 256];

    let (ansi_code, ansi_length) = connect_ansi(
        dbc_ansi,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );
    let (wide_code, wide_length) = connect_wide(
        dbc_wide,
        window(1234),
        "Server=db;",
        &mut out_wide,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!((ansi_code, wide_code), (SQL_SUCCESS, SQL_SUCCESS));
    let ansi = text(&out);
    assert_eq!(wide_text(&out_wide), ansi);
    assert_eq!(ansi_length, ansi.len() as SQLSMALLINT);
    assert_eq!(wide_length, ansi.encode_utf16().count() as SQLSMALLINT);
    free_dbc(dbc_ansi);
    free_dbc(dbc_wide);
    free_env(env);
}

#[test]
fn driver_connect_warning_success_still_writes_echo() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    fixture.sidecar.set_mode("connect-success-with-info");
    let env = alloc_env();
    let dbc_ansi = alloc_connect(env);
    let dbc_wide = alloc_connect(env);
    let mut out = [0u8; 256];
    let mut out_wide = [0u16; 256];

    let (ansi_code, ansi_length) = connect_ansi(
        dbc_ansi,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );
    assert_eq!(
        ansi_code,
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc_ansi)
    );
    assert_eq!(diag_state(dbc_ansi), "01000");
    let ansi = text(&out);
    assert!(ansi.contains("Server=db;"), "{ansi}");
    assert_eq!(ansi_length as usize, ansi.len());

    let (wide_code, wide_length) = connect_wide(
        dbc_wide,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out_wide,
        SQL_DRIVER_NOPROMPT,
    );
    assert_eq!(
        wide_code,
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc_wide)
    );
    assert_eq!(diag_state(dbc_wide), "01000");
    let wide = wide_text(&out_wide);
    assert_eq!(wide, ansi);
    assert_eq!(wide_length as usize, ansi.encode_utf16().count());

    free_dbc(dbc_ansi);
    free_dbc(dbc_wide);
    free_env(env);
}

#[test]
fn driver_connect_prompt_w_pair_safe_truncation() {
    let _fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    let env = alloc_env();
    let dbc_full = alloc_connect(env);
    let dbc_short = alloc_connect(env);
    install([
        submit(&[("Server", "\u{1F600}\u{1F600}")]),
        submit(&[("Server", "\u{1F600}\u{1F600}")]),
    ]);
    let mut full = [0u16; 256];

    let (full_code, full_length) = connect_wide(
        dbc_full,
        window(1234),
        "Server=db;",
        &mut full,
        SQL_DRIVER_PROMPT,
    );
    assert_eq!(full_code, SQL_SUCCESS);

    let high = full
        .iter()
        .position(|unit| (0xD800..=0xDBFF).contains(unit))
        .expect("a surrogate pair");
    let mut short = [0u16; 256];
    let (short_code, short_length) = connect_wide(
        dbc_short,
        window(1234),
        "Server=db;",
        &mut short[..high + 2],
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(short_code, SQL_SUCCESS_WITH_INFO);
    expect_state(dbc_short, "01004");
    assert_eq!(short_length, full_length);
    let copied = short.iter().position(|unit| *unit == 0).expect("a NUL");
    assert_eq!(copied, high, "the surrogate pair was split");
    assert_eq!(&short[..high], &full[..high]);
    free_dbc(dbc_full);
    free_dbc(dbc_short);
    free_env(env);
}

// -------------------------------------------------------------------------
// Explicit DRIVER suppresses the DSN lookup
// -------------------------------------------------------------------------

fn connect_sql(dbc: SQLHDBC, server: &str, user: &str, auth: &str) -> SQLRETURN {
    let mut server = server.as_bytes().to_vec();
    server.push(0);
    let mut user = user.as_bytes().to_vec();
    user.push(0);
    let mut auth = auth.as_bytes().to_vec();
    auth.push(0);
    // SAFETY: the buffers are NUL-terminated and the handle is live.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            auth.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    }
}

fn connect_sql_wide(dbc: SQLHDBC, server: &str, user: &str, auth: &str) -> SQLRETURN {
    let mut server: Vec<SQLWCHAR> = server.encode_utf16().chain(Some(0)).collect();
    let mut user: Vec<SQLWCHAR> = user.encode_utf16().chain(Some(0)).collect();
    let mut auth: Vec<SQLWCHAR> = auth.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the buffers are NUL-terminated and the handle is live.
    unsafe {
        SQLConnectW(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            auth.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    }
}

#[test]
fn driver_connect_noprompt_explicit_driver_forwards_raw_and_echoes_raw() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Database", "dsn-db")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let raw = "DSN=Sales;DRIVER=App Driver;Server=explicit;UID=u;PWD={a;b};";
    let mut out = [0u8; 256];

    let (return_code, length) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        raw,
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(text(&out), raw);
    assert_eq!(length, raw.len() as SQLSMALLINT);
    let report = fixture.report();
    // The echo above proves the exact raw string; the host sends Basic
    // material and the wire string omits PWD.
    assert!(
        report
            .lines()
            .any(|line| line == "DSN=Sales;DRIVER=App Driver;Server=explicit;UID=u;"),
        "the raw input was not forwarded: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the structured Basic wire string must omit PWD: {report}"
    );
    assert!(!report.contains("dsn-server"), "a DSN value was forwarded");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_explicit_driver_suppresses_lookup() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Database", "dsn-db")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let raw = "DSN=Sales;DRIVER=App Driver;Server=h\u{00e9}llo;";
    let mut out = [0u16; 256];

    let (return_code, length) = connect_wide(
        dbc,
        std::ptr::null_mut(),
        raw,
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(wide_text(&out), raw);
    let expected: Vec<SQLWCHAR> = raw.encode_utf16().collect();
    assert_eq!(&out[..expected.len()], expected.as_slice());
    assert_eq!(length, expected.len() as SQLSMALLINT);
    let report = fixture.report();
    assert!(
        report.lines().any(|line| line == raw),
        "the raw input was not forwarded: {report}"
    );
    assert!(!report.contains("dsn-server"), "a DSN value was forwarded");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_explicit_driver_prefill_omits_dsn_values() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[
            ("Server", "dsn-server"),
            ("Port", "1111"),
            ("Region", "west"),
        ],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;DRIVER=Custom Driver;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    let plan = &dialog.observed()[0];
    assert_eq!(plan.driver, "Custom Driver");
    assert_eq!(plan.dsn, None);
    assert_eq!(plan.values.get("Server"), None, "a DSN value prefilled");
    assert_eq!(plan.values.get("Port").map(String::as_str), Some("1433"));
    assert_eq!(plan.values.get("Region"), None, "a DSN value prefilled");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_explicit_driver_completed_string_omits_dsn_values() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[
            ("Server", "dsn-server"),
            ("Port", "1111"),
            ("Region", "west"),
        ],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 512];

    let (return_code, length) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;DRIVER=Custom Driver;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    let expected = "DSN=Sales;DRIVER=Custom Driver;Server=db;Port=1433;Encrypt=true;Timeout=30;";
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(text(&out), expected);
    assert_eq!(length, expected.len() as SQLSMALLINT);
    assert!(!text(&out).contains("dsn-server"), "a DSN value completed");
    assert!(!text(&out).contains("1111"), "a DSN value completed");
    assert!(!text(&out).contains("Region"), "a DSN value completed");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_explicit_driver_echoes_raw_when_complete() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Port", "1111")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let raw = "DSN=Sales;DRIVER=Custom Driver;Server=db;";
    let mut out = [0u8; 256];

    let (return_code, length) = connect_ansi(dbc, window(1234), raw, &mut out, SQL_DRIVER_COMPLETE);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(text(&out), raw);
    assert_eq!(length, raw.len() as SQLSMALLINT);
    assert!(take_dialog().observed().is_empty(), "a prompt was shown");
    let report = fixture.report();
    assert!(
        report.lines().any(|line| line == raw),
        "the raw input was not forwarded: {report}"
    );
    assert!(!report.contains("dsn-server"), "a DSN value was forwarded");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_explicit_driver_prompts_when_dsn_only_required_missing() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("Port", "1111")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;DRIVER=Custom Driver;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(plan.driver, "Custom Driver");
    assert_eq!(plan.values.get("Server"), None, "a DSN value prefilled");
    assert!(!text(&out).contains("dsn-server"), "a DSN value completed");
    assert!(text(&out).contains("Server=db;"), "{}", text(&out));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_noprompt_explicit_driver_dsn_only_required_08001() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    seed(&fixture.ini(), "Sales", &[("Server", "dsn-server")]);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 128];

    let (return_code, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "DSN=Sales;DRIVER=Custom Driver;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    let message = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(message.contains("Server"), "{message}");
    assert!(!fixture.sent_connect(), "a connect request was sent");
    assert!(
        out.iter().all(|byte| *byte == 0xAA),
        "the output was written"
    );
    free_pair(env, dbc);
}

#[test]
fn connect_resolution_unchanged_by_driver_suppression() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(&fixture.ini(), "Sales", &[("Server", "stored")]);
    let env = alloc_env();
    let dbc = alloc_connect(env);

    let return_code = connect_sql(dbc, "Sales", "u", "p");

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let expected = "DSN=Sales;DRIVER=flex-odbc;UID=u;Server=stored;";
    let report = fixture.report();
    assert!(
        report.lines().any(|line| line == expected),
        "the DSN was not merged: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the structured Basic wire string must omit PWD: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn connect_w_resolution_unchanged_by_driver_suppression() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(&fixture.ini(), "Sales", &[("Server", "stored")]);
    let env = alloc_env();
    let dbc = alloc_connect(env);

    let return_code = connect_sql_wide(dbc, "Sales", "u", "p");

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let expected = "DSN=Sales;DRIVER=flex-odbc;UID=u;Server=stored;";
    let report = fixture.report();
    assert!(
        report.lines().any(|line| line == expected),
        "the DSN was not merged: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the structured Basic wire string must omit PWD: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn oauth2_prompt_mode_launches_the_browser_once() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), None);
    fixture.sidecar.set_mode("auth-both");
    fixture.sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
        "https://prompt.invalid/authorize",
    );
    fixture.sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        "https://prompt.invalid/token",
    );
    fixture
        .sidecar
        .set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "prompt-client");
    fixture
        .sidecar
        .set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    let browser = install_scripted_browser(ScriptedBrowser::new());
    let _transport = install_scripted_transport(ScriptedTransport::new());

    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db")])]);
    let mut out = [0u8; 4096];
    let text = "OAuth2ClientSecret=prompt-secret";

    let (return_code, _) = connect_ansi(dbc, window(1234), text, &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        browser.launched().len(),
        1,
        "the prompt mode must launch the browser once"
    );
    let _ = take_dialog();
    free_pair(env, dbc);
    let _ = take_scripted_browser();
    let _ = take_scripted_transport();
}

// -------------------------------------------------------------------------
// Orchestration placement contract
//
// These characterize the connect orchestration that moves out of
// `sdk/src/odbc/ffi/connection.rs` into a domain module (task
// `7-ffi-orchestration-placement`). They drive only the public entrypoints so
// they survive the move. See
// `docs/test-specs/phase-7/ffi-orchestration-placement.md`.
// -------------------------------------------------------------------------

#[test]
fn driver_connect_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(&fixture.ini(), "Sales", &[("Server", "stored")]);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let raw = "DSN=Sales;UID=u;PWD=p;";
    let mut out = [0u8; 512];

    let (return_code, length) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        raw,
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    // DSN first, then the resolved DRIVER, the application keywords in input
    // order, then the stored values the application did not supply.
    let expected = "DSN=Sales;DRIVER=flex-odbc;UID=u;PWD=p;Server=stored;";
    assert_eq!(text(&out), expected);
    assert_eq!(length, expected.len() as SQLSMALLINT);
    let report = fixture.report();
    assert!(
        report
            .lines()
            .any(|line| line == "DSN=Sales;DRIVER=flex-odbc;UID=u;Server=stored;"),
        "the completed string was not forwarded: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the structured Basic wire string must omit PWD: {report}"
    );
    assert!(fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    seed(&fixture.ini(), "Sales", &[("Server", "stored")]);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let raw = "DSN=Sales;UID=u;PWD=p;";
    let mut out = [0u16; 512];

    let (return_code, length) = connect_wide(
        dbc,
        std::ptr::null_mut(),
        raw,
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let expected = "DSN=Sales;DRIVER=flex-odbc;UID=u;PWD=p;Server=stored;";
    assert_eq!(wide_text(&out), expected);
    assert_eq!(length, expected.len() as SQLSMALLINT);
    let report = fixture.report();
    assert!(
        report
            .lines()
            .any(|line| line == "DSN=Sales;DRIVER=flex-odbc;UID=u;Server=stored;"),
        "the completed string was not forwarded: {report}"
    );
    assert!(
        !report.contains("PWD="),
        "the structured Basic wire string must omit PWD: {report}"
    );
    assert!(fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_noprompt_empty_string_is_08001_empty_connection() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];

    let (return_code, _) =
        connect_ansi(dbc, std::ptr::null_mut(), "", &mut out, SQL_DRIVER_NOPROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("empty"),
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        out.iter().all(|byte| *byte == 0xAA),
        "the output was written"
    );
    assert!(!fixture.sent_connect(), "a connect request was sent");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_noprompt_empty_string_is_08001_empty_connection() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAAAu16; 64];

    let (return_code, _) =
        connect_wide(dbc, std::ptr::null_mut(), "", &mut out, SQL_DRIVER_NOPROMPT);

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "08001");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("empty"),
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        out.iter().all(|unit| *unit == 0xAAAA),
        "the output was written"
    );
    assert!(!fixture.sent_connect(), "a connect request was sent");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_empty_string_prompts_instead_of_08001() {
    // The completion plan runs before the connect path's empty-string check:
    // COMPLETE is allowed to prompt an empty connection string when the schema
    // has required values.
    let fixture = Fixture::new(SchemaSpec::Valid(REQUIRED_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[("Server", "db"), ("Port", "1433")])]);
    let mut out = [0u8; 256];

    let (return_code, _) = connect_ansi(dbc, window(1234), "", &mut out, SQL_DRIVER_COMPLETE);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(take_dialog().observed().len(), 1, "the prompt did not run");
    assert!(text(&out).contains("Server=db;"), "{}", text(&out));
    assert!(fixture.sent_connect());
    free_pair(env, dbc);
}

#[test]
fn driver_connect_reconnect_while_open_is_08002() {
    let fixture = Fixture::new(SchemaSpec::None, None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 256];

    let (first, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );
    assert_eq!(first, SQL_SUCCESS, "{}", diagnostics(SQL_HANDLE_DBC, dbc));

    // A second SQLDriverConnect on the open DBC is 08002, before any request.
    let (second, _) = connect_ansi(
        dbc,
        std::ptr::null_mut(),
        "Server=db;",
        &mut out,
        SQL_DRIVER_NOPROMPT,
    );
    assert_eq!(second, SQL_ERROR);
    expect_state(dbc, "08002");

    // SQLConnect shares the same precheck on the still-open DBC.
    assert_eq!(connect_sql(dbc, "Sales", "u", "p"), SQL_ERROR);
    expect_state(dbc, "08002");

    let connects = fixture
        .report()
        .lines()
        .filter(|line| *line == "request connect")
        .count();
    assert_eq!(connects, 1, "a rejected reconnect sent a request");
    free_pair(env, dbc);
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
fn provider_enumerate_round_trip_cap_is_im008() {
    let log = temp_path("prompt-enumerate-log");
    let provider = format!(
        "--mode enumerate-forever --invocation-log \"{}\"",
        log.display()
    );
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some(provider.as_str()));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 256];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(
        return_code,
        SQL_ERROR,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    expect_state(dbc, "IM008");
    assert!(
        !fixture.sent_connect(),
        "the capped dialog must not connect"
    );
    assert_eq!(
        invocations(&log),
        9,
        "eight round trips service the provider, the ninth fails the dialog"
    );
    drop(std::fs::remove_file(&log));
    free_pair(env, dbc);
}

#[test]
fn provider_enumerate_without_scope_is_im008() {
    let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some("--mode enumerate-no-scope"));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 256];

    let (return_code, _) =
        connect_ansi(dbc, window(1234), "Server=db;", &mut out, SQL_DRIVER_PROMPT);

    assert_eq!(
        return_code,
        SQL_ERROR,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    expect_state(dbc, "IM008");
    assert!(
        !fixture.sent_connect(),
        "a malformed action must not connect"
    );
    free_pair(env, dbc);
}

// -------------------------------------------------------------------------
// ADR 0039 credential prompting, retry-once, editable keys, provider request
// -------------------------------------------------------------------------

fn password_is_blank(values: &BTreeMap<String, String>) -> bool {
    match values.get("PWD") {
        None => true,
        Some(value) => value.is_empty(),
    }
}

fn report_count(report: &str, line: &str) -> usize {
    report.lines().filter(|entry| *entry == line).count()
}

fn set_connection_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes are passed
    // by value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn connection_uinteger(dbc: SQLHDBC, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the output buffer is a
    // SQLUINTEGER, the width these attributes use.
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

/// Run COMPLETE expecting no dialog. The scripted dialog is left armed with
/// Cancel, so an unexpected prompt returns SQL_NO_DATA and fails the test.
#[allow(clippy::needless_pass_by_value)]
fn complete_no_prompt(fixture: Fixture, input: &str, expected: Result<(), &str>, label: &str) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 512];

    let (return_code, _) = connect_ansi(dbc, window(1234), input, &mut out, SQL_DRIVER_COMPLETE);

    match expected {
        Ok(()) => assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{label}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        ),
        Err(state) => {
            assert_eq!(
                return_code,
                SQL_ERROR,
                "{label}: expected {state}: {}",
                diagnostics(SQL_HANDLE_DBC, dbc)
            );
            expect_state(dbc, state);
            assert!(
                out.iter().all(|byte| *byte == 0xAA),
                "{label}: a failed connect wrote an output string"
            );
        }
    }
    assert!(
        take_dialog().observed().is_empty(),
        "{label}: COMPLETE prompted when it must not"
    );
    let report = fixture.report();
    assert_eq!(
        report_count(&report, "request connect"),
        1,
        "{label}: expected exactly one connect request: {report}"
    );
    free_pair(env, dbc);
}

/// OAuth2 process-global seams and cache root for one test; Drop restores them.
struct OAuthSeams {
    _cache_root: EnvGuard,
    cache_dir: std::path::PathBuf,
}

impl OAuthSeams {
    fn begin(tag: &str) -> Self {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        clear_token_cache();
        let cache_dir = temp_path(tag);
        std::fs::create_dir_all(&cache_dir).expect("create the OAuth cache root");
        let cache_root = EnvGuard::new();
        cache_root.set("FLEX_ODBC_OAUTH_CACHE_ROOT", cache_dir.as_os_str());
        Self {
            _cache_root: cache_root,
            cache_dir,
        }
    }
}

impl Drop for OAuthSeams {
    fn drop(&mut self) {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        clear_token_cache();
        drop(std::fs::remove_dir_all(&self.cache_dir));
    }
}

/// A complete OAuth2 provider environment for the mock sidecar.
fn install_oauth2_provider(sidecar: &SidecarConfig, suffix: &str, flow: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", flow);
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_ISSUER",
        &format!("https://issuer-{suffix}.invalid"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
        &format!("https://authorize-{suffix}.invalid/authorize"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{suffix}.invalid/token"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{suffix}"));
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{suffix}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        &format!("https://device-{suffix}.invalid/device"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
}

#[test]
fn driver_connect_complete_dsn_uid_without_pwd_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("UID", "dsn-user")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "dsn-server"),
        ("UID", "dsn-user"),
        ("PWD", "secret"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(
        plan.values.get("Server").map(String::as_str),
        Some("dsn-server")
    );
    assert_eq!(plan.values.get("UID").map(String::as_str), Some("dsn-user"));
    assert!(
        password_is_blank(&plan.values),
        "the missing password was prefilled"
    );
    assert_eq!(plan.editable_keys, vec!["PWD".to_owned()]);
    let echoed = text(&out);
    assert!(echoed.contains("UID=dsn-user;"), "{echoed}");
    assert!(echoed.contains("PWD=secret;"), "{echoed}");
    assert!(!echoed.contains("wrong"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_empty_pwd_prompts() {
    let _fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "secret"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert!(password_is_blank(&plan.values));
    let echoed = text(&out);
    assert!(echoed.contains("UID=user;"), "{echoed}");
    assert!(echoed.contains("PWD=secret;"), "{echoed}");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_prompt_password_entered_echo() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(plan.values.get("UID").map(String::as_str), Some("user"));
    assert!(password_is_blank(&plan.values));
    assert_eq!(plan.editable_keys, vec!["PWD".to_owned()]);
    let echoed = text(&out);
    assert!(echoed.contains("Server=db;"), "{echoed}");
    assert!(echoed.contains("UID=user;"), "{echoed}");
    assert!(echoed.contains("PWD=secret-pw;"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_prompt_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;UID=user;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(diag_count(dbc), 0);
    assert!(!fixture.sent_connect());
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert_eq!(dialog.observed()[0].editable_keys, vec!["PWD".to_owned()]);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_prompts_and_retries_once() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "right"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, length) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=wrong;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert_eq!(
        dialog.observed()[0].editable_keys,
        vec!["PWD".to_owned(), "UID".to_owned()]
    );
    let echoed = text(&out);
    assert_eq!(length, echoed.len() as SQLSMALLINT);
    assert!(echoed.contains("UID=user;"), "{echoed}");
    assert!(echoed.contains("PWD=right;"), "{echoed}");
    assert!(!echoed.contains("wrong"), "{echoed}");
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        2,
        "the retry must connect exactly once"
    );
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_rejection_no_reprompt() {
    let log = temp_path("retry-reject-provider");
    let provider = format!("--mode ok --invocation-log \"{}\"", log.display());
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), Some(provider.as_str()));
    fixture.sidecar.set_mode("fail");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;UID=user;PWD=wrong;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "28000");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(
        invocations(&log),
        1,
        "the provider was invoked again after the retry failed"
    );
    assert!(
        take_dialog().observed().is_empty(),
        "the built-in dialog ran"
    );
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        2,
        "the initial attempt and one prompted retry"
    );
    drop(std::fs::remove_file(&log));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("fail");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;UID=user;PWD=wrong;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(diag_count(dbc), 0);
    assert_eq!(take_dialog().observed().len(), 1);
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        1,
        "cancel must not send the retry connect"
    );
    // SAFETY: the DBC handle is live; it was never opened by the cancelled retry.
    assert_eq!(unsafe { SQLDisconnect(dbc) }, SQL_ERROR);
    expect_state(dbc, "08003");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_required_password_editable() {
    // Missing-password prompt: only PWD stays editable among non-required controls.
    {
        let _fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[
            ("Server", "db"),
            ("UID", "user"),
            ("PWD", "secret"),
        ])]);
        let mut out = [0u8; 512];

        let (return_code, _) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;UID=user;",
            &mut out,
            SQL_DRIVER_COMPLETE_REQUIRED,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let dialog = take_dialog();
        assert_eq!(dialog.observed().len(), 1);
        let plan = &dialog.observed()[0];
        assert!(plan.required_only);
        assert_eq!(plan.editable_keys, vec!["PWD".to_owned()]);
        let fields: Vec<_> = DialogModel::new(plan)
            .tabs()
            .into_iter()
            .flat_map(|tab| tab.fields)
            .collect();
        let field = |key: &str| {
            fields
                .iter()
                .find(|field| field.key == key)
                .unwrap_or_else(|| panic!("missing field {key}"))
        };
        assert!(!field("Server").disabled);
        assert!(field("UID").disabled);
        assert!(!field("PWD").disabled);
        assert!(field("Port").disabled);
        assert!(field("Encrypt").disabled);
        assert!(field("Timeout").disabled);
        free_pair(env, dbc);
    }

    // 28000 retry prompt: PWD and the schema's user property stay editable.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("connect-fail-once");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[
            ("Server", "db"),
            ("UID", "user"),
            ("PWD", "right"),
        ])]);
        let mut out = [0u8; 512];

        let (return_code, _) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;UID=user;PWD=wrong;",
            &mut out,
            SQL_DRIVER_COMPLETE_REQUIRED,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let dialog = take_dialog();
        assert_eq!(dialog.observed().len(), 1);
        let plan = &dialog.observed()[0];
        assert!(plan.required_only);
        assert_eq!(plan.editable_keys, vec!["PWD".to_owned(), "UID".to_owned()]);
        let fields: Vec<_> = DialogModel::new(plan)
            .tabs()
            .into_iter()
            .flat_map(|tab| tab.fields)
            .collect();
        let field = |key: &str| {
            fields
                .iter()
                .find(|field| field.key == key)
                .unwrap_or_else(|| panic!("missing field {key}"))
        };
        assert!(!field("Server").disabled);
        assert!(!field("UID").disabled);
        assert!(!field("PWD").disabled);
        assert!(field("Port").disabled);
        assert!(field("Encrypt").disabled);
        assert!(field("Timeout").disabled);
        assert_eq!(
            report_count(&fixture.report(), "request connect"),
            2,
            "the retry must connect once"
        );
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_noprompt_uid_without_pwd_28000_no_prompt() {
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("fail");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0xAAu8; 128];

        let (return_code, _) = connect_ansi(
            dbc,
            std::ptr::null_mut(),
            "Server=db;UID=user;",
            &mut out,
            SQL_DRIVER_NOPROMPT,
        );

        assert_eq!(return_code, SQL_ERROR);
        expect_state(dbc, "28000");
        assert!(
            out.iter().all(|byte| *byte == 0xAA),
            "a failed connect wrote an output string"
        );
        assert!(take_dialog().observed().is_empty());
        assert_eq!(
            report_count(&fixture.report(), "request connect"),
            1,
            "NOPROMPT must not retry the 28000"
        );
        free_pair(env, dbc);
    }

    {
        let fixture = Fixture::new(SchemaSpec::Valid(REQUIRED_PWD_SCHEMA), None);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0xAAu8; 128];

        let (return_code, _) = connect_ansi(
            dbc,
            std::ptr::null_mut(),
            "Server=db;UID=user;",
            &mut out,
            SQL_DRIVER_NOPROMPT,
        );

        assert_eq!(return_code, SQL_ERROR);
        expect_state(dbc, "08001");
        assert!(out.iter().all(|byte| *byte == 0xAA));
        assert!(take_dialog().observed().is_empty());
        assert!(
            !fixture.sent_connect(),
            "required PWD must fail before connect"
        );
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_prompt_unchanged() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "secret"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=secret;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1, "PROMPT must always prompt");
    let plan = &dialog.observed()[0];
    assert_eq!(plan.mode, Mode::ConnectPrompt);
    assert_eq!(plan.values.get("Server").map(String::as_str), Some("db"));
    assert_eq!(plan.values.get("UID").map(String::as_str), Some("user"));
    assert_eq!(plan.values.get("PWD").map(String::as_str), Some("secret"));
    assert!(text(&out).contains("PWD=secret;"), "{}", text(&out));
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_anonymous_no_prompt() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        take_dialog().observed().is_empty(),
        "an anonymous connection must not prompt"
    );
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_integrated_oauth2_certificate_no_prompt() {
    // Integrated accepted.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-both");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;Trusted_Connection=yes;",
            Ok(()),
            "integrated accepted",
        );
    }
    // Integrated rejected 28000: non-password family never prompts or retries.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-reject");
        fixture
            .sidecar
            .set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "integrated");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;Trusted_Connection=yes;",
            Err("28000"),
            "integrated rejected",
        );
    }
    // Certificate accepted.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-both");
        let input = format!("Server=db;UID=user;CertificateThumbprint={THUMBPRINT};");
        complete_no_prompt(fixture, &input, Ok(()), "certificate accepted");
    }
    // Certificate rejected 28000.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-reject");
        fixture
            .sidecar
            .set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "certificate");
        let input = format!("Server=db;UID=user;CertificateThumbprint={THUMBPRINT};");
        complete_no_prompt(fixture, &input, Err("28000"), "certificate rejected");
    }
    // OAuth2 accepted.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-both");
        install_oauth2_provider(&fixture.sidecar, "alt-oauth2-ok", "client_credentials");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;OAuth2AccessToken=literal;",
            Ok(()),
            "oauth2 accepted",
        );
    }
    // OAuth2 rejected 28000.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("auth-reject");
        fixture
            .sidecar
            .set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");
        install_oauth2_provider(&fixture.sidecar, "alt-oauth2-reject", "client_credentials");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;OAuth2AccessToken=literal;",
            Err("28000"),
            "oauth2 rejected",
        );
    }
}

#[test]
fn driver_connect_complete_28000_no_schema_or_no_pwd_property_returns_28000() {
    {
        let fixture = Fixture::new(SchemaSpec::None, None);
        fixture.sidecar.set_mode("fail");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;PWD=wrong;",
            Err("28000"),
            "no schema",
        );
    }
    {
        let fixture = Fixture::new(SchemaSpec::Valid(NO_PWD_SCHEMA), None);
        fixture.sidecar.set_mode("fail");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        complete_no_prompt(
            fixture,
            "Server=db;UID=user;PWD=wrong;",
            Err("28000"),
            "schema without PWD",
        );
    }
}

#[test]
fn driver_connect_complete_28000_retry_prefill_blanks_password() {
    // Stored and explicit wrong passwords are removed from the retry prefill,
    // the forwarded string, and the echo.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("connect-fail-once");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        seed(
            &fixture.ini(),
            "Sales",
            &[
                ("Server", "dsn-server"),
                ("UID", "dsn-user"),
                ("PWD", "stored-wrong"),
            ],
        );
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[("Server", "dsn-server"), ("UID", "dsn-user")])]);
        let mut out = [0u8; 512];

        let (return_code, length) = connect_ansi(
            dbc,
            window(1234),
            "DSN=Sales;PWD=explicit-wrong;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let dialog = take_dialog();
        assert_eq!(dialog.observed().len(), 1);
        let plan = &dialog.observed()[0];
        assert_eq!(
            plan.values.get("Server").map(String::as_str),
            Some("dsn-server")
        );
        assert_eq!(plan.values.get("UID").map(String::as_str), Some("dsn-user"));
        assert!(
            password_is_blank(&plan.values),
            "a wrong password was prefilled"
        );
        assert!(
            !plan
                .values
                .values()
                .any(|value| value == "explicit-wrong" || value == "stored-wrong"),
            "a wrong password survived the retry prefill"
        );
        assert_eq!(plan.editable_keys, vec!["PWD".to_owned(), "UID".to_owned()]);
        let echoed = text(&out);
        assert_eq!(length, echoed.len() as SQLSMALLINT);
        assert!(echoed.contains("Server=dsn-server;"), "{echoed}");
        assert!(echoed.contains("UID=dsn-user;"), "{echoed}");
        assert!(!echoed.contains("PWD="), "{echoed}");
        assert!(!echoed.contains("explicit-wrong"), "{echoed}");
        assert!(!echoed.contains("stored-wrong"), "{echoed}");
        let report = fixture.report();
        assert_eq!(report_count(&report, "request connect"), 2, "{report}");
        assert_eq!(
            report.lines().filter(|line| line.contains("PWD=")).count(),
            0,
            "the retry forwarded or re-sent a cleared password: {report}"
        );
        assert!(
            report.lines().any(|line| line == "auth basic"),
            "the first attempt must record Basic material: {report}"
        );
        assert!(
            report.lines().any(|line| line == "auth uid_only"),
            "the cleared-password retry must record UID-only material: {report}"
        );
        free_pair(env, dbc);
    }

    // An entered blank password is omitted from the completed string.
    {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("connect-fail-once");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[("Server", "db"), ("UID", "user"), ("PWD", "")])]);
        let mut out = [0u8; 512];

        let (return_code, length) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;UID=user;PWD=wrong;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let dialog = take_dialog();
        assert_eq!(dialog.observed().len(), 1);
        assert!(password_is_blank(&dialog.observed()[0].values));
        let echoed = text(&out);
        assert_eq!(length, echoed.len() as SQLSMALLINT);
        assert!(
            !echoed.contains("PWD="),
            "a blank password was echoed: {echoed}"
        );
        assert!(!echoed.contains("wrong"), "{echoed}");
        let report = fixture.report();
        assert_eq!(report_count(&report, "request connect"), 2, "{report}");
        assert_eq!(
            report.lines().filter(|line| line.contains("PWD=")).count(),
            0,
            "a blank retry password was forwarded: {report}"
        );
        assert!(
            report.lines().any(|line| line == "auth basic"),
            "the first attempt must record Basic material: {report}"
        );
        assert!(
            report.lines().any(|line| line == "auth uid_only"),
            "the blank-password retry must record UID-only material: {report}"
        );
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_complete_28000_retry_replays_pre_connect_attributes() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    fixture.sidecar.set_env("MOCK_SIDECAR_TRANSACTIONS", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS
    );
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "right"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=wrong;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(take_dialog().observed().len(), 1);
    assert_eq!(
        connection_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as SQLUINTEGER)
    );
    let report = fixture.report();
    let connects: Vec<usize> = report
        .lines()
        .enumerate()
        .filter_map(|(index, line)| (line == "request connect").then_some(index))
        .collect();
    assert_eq!(connects.len(), 2, "{report}");
    let between: Vec<&str> = report
        .lines()
        .skip(connects[0] + 1)
        .take(connects[1] - connects[0] - 1)
        .collect();
    assert!(
        between.contains(&"request free_connect"),
        "the retry did not release the failed connection: {report}"
    );
    assert!(
        !between.contains(&"request set_attribute"),
        "the recorded autocommit replays only after a successful connect: {report}"
    );
    assert!(
        report_count(&report, "request set_attribute") >= 1,
        "the pre-connect autocommit was not replayed after connect: {report}"
    );
    let set_attribute_lines: Vec<usize> = report
        .lines()
        .enumerate()
        .filter_map(|(index, line)| (line == "request set_attribute").then_some(index))
        .collect();
    assert!(
        set_attribute_lines.iter().all(|index| *index > connects[1]),
        "the autocommit replay must follow the successful connect: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_wide_mirrors_ansi() {
    let (ansi, ansi_length) = {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("connect-fail-once");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[
            ("Server", "db"),
            ("UID", "user"),
            ("PWD", "secret"),
        ])]);
        let mut out = [0u8; 512];

        let (return_code, length) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;UID=user;PWD=wrong;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(take_dialog().observed().len(), 1);
        assert_eq!(report_count(&fixture.report(), "request connect"), 2);
        free_pair(env, dbc);
        (text(&out), length)
    };
    let (wide, wide_length) = {
        let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
        fixture.sidecar.set_mode("connect-fail-once");
        fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([submit(&[
            ("Server", "db"),
            ("UID", "user"),
            ("PWD", "secret"),
        ])]);
        let mut out = [0u16; 512];

        let (return_code, length) = connect_wide(
            dbc,
            window(1234),
            "Server=db;UID=user;PWD=wrong;",
            &mut out,
            SQL_DRIVER_COMPLETE,
        );

        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(take_dialog().observed().len(), 1);
        assert_eq!(report_count(&fixture.report(), "request connect"), 2);
        free_pair(env, dbc);
        (wide_text(&out), length)
    };

    assert_eq!(wide, ansi);
    assert_eq!(ansi_length, ansi.len() as SQLSMALLINT);
    assert_eq!(wide_length, wide.encode_utf16().count() as SQLSMALLINT);
    assert!(ansi.contains("UID=user;"), "{ansi}");
    assert!(ansi.contains("PWD=secret;"), "{ansi}");
    assert!(!ansi.contains("wrong"), "{ansi}");
}

#[test]
fn driver_connect_complete_28000_retry_savefile_omits_secrets() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let save_path = temp_path("retry-savefile.dsn");
    let save_text = save_path.to_string_lossy().replace('\\', "/");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "right"),
    ])]);
    let mut out = [0u8; 512];

    let input = format!("Server=db;UID=user;PWD=wrong;SAVEFILE={save_text};");
    let (return_code, _) = connect_ansi(dbc, window(1234), &input, &mut out, SQL_DRIVER_COMPLETE);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(take_dialog().observed().len(), 1);
    let echoed = text(&out);
    assert!(echoed.contains("UID=user;"), "{echoed}");
    assert!(echoed.contains("SAVEFILE="), "{echoed}");
    assert!(!echoed.contains("PWD="), "SAVEFILE echo kept PWD: {echoed}");
    assert!(!echoed.contains("right"), "{echoed}");
    assert!(!echoed.contains("wrong"), "{echoed}");
    drop(std::fs::remove_file(&save_path));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_does_not_persist() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("UID", "dsn-user")],
    );
    let before: Vec<(String, String)> = fixture
        .ini()
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present")
        .values()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let sources_before = fixture.ini().data_sources(Scope::User).expect("sources");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "dsn-server"),
        ("UID", "dsn-user"),
        ("PWD", "right"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;PWD=wrong;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(take_dialog().observed().len(), 1);
    let entry = fixture
        .ini()
        .read_dsn_in(Scope::User, "Sales")
        .expect("read")
        .expect("present");
    let after: Vec<(String, String)> = entry
        .values()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    assert_eq!(before, after, "the retry prompt changed the registry entry");
    assert_eq!(
        fixture.ini().data_sources(Scope::User).expect("sources"),
        sources_before
    );
    assert_eq!(entry.get("PWD"), None);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_provider_request_editable_keys() {
    let recorded = temp_path("retry-provider-request");
    let log = temp_path("retry-provider-invocations");
    let provider = format!(
        "--mode ok --record-request \"{}\" --invocation-log \"{}\"",
        recorded.display(),
        log.display()
    );
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), Some(provider.as_str()));
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=wrong;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        take_dialog().observed().is_empty(),
        "the built-in dialog ran with a provider configured"
    );
    assert_eq!(
        invocations(&log),
        1,
        "the provider was invoked more than once"
    );
    let recorded_text = std::fs::read_to_string(&recorded).expect("read the recorded request");
    let request: serde_json::Value =
        serde_json::from_str(&recorded_text).expect("parse the recorded request");
    assert_eq!(request["contract"].as_str(), Some("flex-odbc-setup/1"));
    assert_eq!(request["mode"].as_str(), Some("connect_prompt"));
    assert_eq!(request["flags"]["required_only"].as_bool(), Some(false));
    assert_eq!(
        request["flags"]["editable_keys"],
        serde_json::json!(["PWD", "UID"])
    );
    let values = &request["values"];
    assert_eq!(values["Server"].as_str(), Some("db"));
    assert_eq!(values["UID"].as_str(), Some("user"));
    let pwd_blank = match values.get("PWD") {
        None => true,
        Some(value) => value.is_null() || value.as_str() == Some(""),
    };
    assert!(
        pwd_blank,
        "PWD prefill was not blank: {:?}",
        values.get("PWD")
    );

    let config = DriverConfig::load().expect("config").config;
    let engine = SetupEngine::from_config("flex-odbc", &config).expect("engine");
    let editable = vec!["PWD".to_owned(), "UID".to_owned()];
    let request = engine
        .provider_request(
            Mode::ConnectPrompt,
            None,
            Scope::User,
            Some("1234"),
            &BTreeMap::new(),
            None,
            false,
            &editable,
        )
        .expect("request");
    assert_eq!(request.flags.editable_keys, editable);
    assert!(!request.flags.required_only);

    let flags: SetupFlags =
        serde_json::from_str(r#"{"test":false,"required_only":true,"future_flag":{"nested":1}}"#)
            .expect("unknown provider flag fields are ignored");
    assert!(flags.required_only);
    assert!(flags.editable_keys.is_empty());

    drop(std::fs::remove_file(&recorded));
    drop(std::fs::remove_file(&log));
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_auth_config_28000_no_prompt() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("auth-config-fail");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 128];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;UID=user;PWD=wrong;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "28000");
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(
        take_dialog().observed().is_empty(),
        "an auth_config failure must not prompt"
    );
    let report = fixture.report();
    assert_eq!(report_count(&report, "request auth_config"), 1, "{report}");
    assert_eq!(report_count(&report, "request connect"), 0, "{report}");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_sidecar_selected_oauth2_no_prompt() {
    let _seams = OAuthSeams::begin("sidecar-oauth2");
    let _browser = install_scripted_browser(ScriptedBrowser::new());
    let _transport = install_scripted_transport(ScriptedTransport::new());
    let _presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
    let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("auth-reject");
    fixture
        .sidecar
        .set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    fixture
        .sidecar
        .set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");
    install_oauth2_provider(&fixture.sidecar, "sidecar-selected", "device_code");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 128];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "28000");
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(
        take_dialog().observed().is_empty(),
        "a sidecar-selected OAuth2 family must not prompt"
    );
    let report = fixture.report();
    assert_eq!(report_count(&report, "request auth_config"), 1, "{report}");
    assert_eq!(report_count(&report, "request connect"), 1, "{report}");
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_anonymous_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("connect-fail-once");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "secret"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, length) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(plan.editable_keys, vec!["PWD".to_owned(), "UID".to_owned()]);
    assert!(password_is_blank(&plan.values));
    let echoed = text(&out);
    assert_eq!(length, echoed.len() as SQLSMALLINT);
    assert!(echoed.contains("UID=user;"), "{echoed}");
    assert!(echoed.contains("PWD=secret;"), "{echoed}");
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        2,
        "the anonymous attempt and one prompted retry"
    );
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_28000_retry_second_28000_returns_error() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("fail");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "right"),
    ])]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;UID=user;PWD=wrong;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "28000");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(
        take_dialog().observed().len(),
        1,
        "the second 28000 must not prompt again"
    );
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        2,
        "the retry must not loop"
    );
    free_pair(env, dbc);
}

// -------------------------------------------------------------------------
// Missing-UID prompt (task sql-browse-connect)
// -------------------------------------------------------------------------

#[test]
fn driver_connect_complete_pwd_without_uid_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "alice"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;PWD=secret-pw;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(plan.values.get("Server").map(String::as_str), Some("db"));
    assert_eq!(
        plan.values.get("PWD").map(String::as_str),
        Some("secret-pw")
    );
    assert_eq!(plan.values.get("Port").map(String::as_str), Some("1433"));
    assert_eq!(plan.values.get("Encrypt").map(String::as_str), Some("true"));
    assert_eq!(plan.values.get("Timeout").map(String::as_str), Some("30"));
    assert!(plan.secret_keys.iter().any(|key| key == "PWD"));
    assert_eq!(plan.editable_keys, vec!["UID".to_owned(), "PWD".to_owned()]);
    let fields: Vec<_> = DialogModel::new(plan)
        .tabs()
        .into_iter()
        .flat_map(|tab| tab.fields)
        .collect();
    let password = fields
        .iter()
        .find(|field| field.key == "PWD")
        .expect("missing PWD field");
    assert!(password.secret, "the supplied PWD must be masked");
    assert_eq!(password.text, "secret-pw");
    let echoed = text(&out);
    assert!(echoed.contains("Server=db;"), "{echoed}");
    assert!(echoed.contains("UID=alice;"), "{echoed}");
    assert!(echoed.contains("PWD=secret-pw;"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_required_pwd_without_uid_prompts() {
    let _fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "alice"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;PWD=secret-pw;",
        &mut out,
        SQL_DRIVER_COMPLETE_REQUIRED,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert!(plan.required_only);
    assert_eq!(plan.editable_keys, vec!["UID".to_owned(), "PWD".to_owned()]);
    let fields: Vec<_> = DialogModel::new(plan)
        .tabs()
        .into_iter()
        .flat_map(|tab| tab.fields)
        .collect();
    let field = |key: &str| {
        fields
            .iter()
            .find(|field| field.key == key)
            .unwrap_or_else(|| panic!("missing field {key}"))
    };
    assert!(!field("Server").disabled);
    assert!(!field("UID").disabled, "the user ID must stay editable");
    assert!(!field("PWD").disabled);
    assert!(field("Port").disabled);
    assert!(field("Encrypt").disabled);
    assert!(field("Timeout").disabled);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_pwd_without_uid_cancel_no_data() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(diag_count(dbc), 0);
    assert!(!fixture.sent_connect());
    // SAFETY: the DBC handle is live and was never connected.
    assert_eq!(unsafe { SQLDisconnect(dbc) }, SQL_ERROR);
    expect_state(dbc, "08003");
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert_eq!(
        dialog.observed()[0].editable_keys,
        vec!["UID".to_owned(), "PWD".to_owned()]
    );
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_pwd_without_uid_blank_uid_im001() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", ""),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM001");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(
        take_dialog().observed().len(),
        1,
        "no second prompt may run"
    );
    assert_eq!(report_count(&fixture.report(), "request connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_removed_key_no_prompt_im001() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;PWD=secret-pw;ApiKeyFile=legacy;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM001");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(take_dialog().observed().is_empty());
    assert_eq!(report_count(&fixture.report(), "request connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_contradictory_selector_no_prompt_im001() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text =
            b"Server=db;PWD=secret-pw;Trusted_Connection=yes;Integrated Security=no;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM001");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(take_dialog().observed().is_empty());
    assert_eq!(report_count(&fixture.report(), "request connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_noprompt_pwd_without_uid_im001() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_NOPROMPT,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "IM001");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert!(take_dialog().observed().is_empty());
    assert_eq!(report_count(&fixture.report(), "request connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_prompt_pwd_without_uid_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "alice"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;PWD=secret-pw;",
        &mut out,
        SQL_DRIVER_PROMPT,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert!(
        dialog.observed()[0].editable_keys.is_empty(),
        "PROMPT keeps its existing editable keys"
    );
    let echoed = text(&out);
    assert!(echoed.contains("UID=alice;"), "{echoed}");
    assert!(echoed.contains("PWD=secret-pw;"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_w_complete_pwd_without_uid_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "alice"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0u16; 512];

    let (return_code, length) = connect_wide(
        dbc,
        window(1234),
        "Server=db;PWD=secret-pw;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let echoed = wide_text(&out);
    assert_eq!(length as usize, echoed.encode_utf16().count());
    assert!(echoed.contains("Server=db;"), "{echoed}");
    assert!(echoed.contains("UID=alice;"), "{echoed}");
    assert!(echoed.contains("PWD=secret-pw;"), "{echoed}");
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_pwd_without_uid_provider_request_editable_keys() {
    // Declared schema spelling ("Uid") is preserved in editable_keys and
    // required_only is set for COMPLETE_REQUIRED.
    {
        let recorded = temp_path("missing-uid-provider-request");
        let log = temp_path("missing-uid-provider-invocations");
        let provider = format!(
            "--mode ok --record-request \"{}\" --invocation-log \"{}\"",
            recorded.display(),
            log.display()
        );
        let _fixture = Fixture::new(
            SchemaSpec::Valid(MIXED_CASE_USER_SCHEMA),
            Some(provider.as_str()),
        );
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0u8; 512];

        let (return_code, _) = connect_ansi(
            dbc,
            window(1234),
            "Server=db;PWD=secret-pw;",
            &mut out,
            SQL_DRIVER_COMPLETE_REQUIRED,
        );

        assert_eq!(return_code, SQL_ERROR);
        expect_state(dbc, "IM001");
        assert_eq!(invocations(&log), 1);
        assert!(take_dialog().observed().is_empty());
        let recorded_text = std::fs::read_to_string(&recorded).expect("read the request");
        let request: serde_json::Value =
            serde_json::from_str(&recorded_text).expect("parse the request");
        assert_eq!(request["contract"].as_str(), Some("flex-odbc-setup/1"));
        assert_eq!(
            request["flags"]["editable_keys"],
            serde_json::json!(["Uid", "PWD"])
        );
        assert_eq!(request["flags"]["required_only"].as_bool(), Some(true));
        assert_eq!(request["values"]["Server"].as_str(), Some("db"));
        assert_eq!(request["values"]["PWD"].as_str(), Some("secret-pw"));
        assert_eq!(report_count(&_fixture.report(), "request connect"), 0);
        drop(std::fs::remove_file(&recorded));
        drop(std::fs::remove_file(&log));
        free_pair(env, dbc);
    }
    // A schema that declares no user property never prompts.
    {
        let log = temp_path("missing-uid-no-user-invocations");
        let provider = format!("--mode ok --invocation-log \"{}\"", log.display());
        let fixture = Fixture::new(SchemaSpec::Valid(SCHEMA), Some(provider.as_str()));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0xAAu8; 64];
        let mut length: SQLSMALLINT = 12345;

        let return_code = unsafe {
            let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
            SQLDriverConnect(
                dbc,
                window(1234),
                text.as_mut_ptr(),
                SQL_NTS_LEN,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut length,
                SQL_DRIVER_COMPLETE,
            )
        };

        assert_eq!(return_code, SQL_ERROR);
        expect_state(dbc, "IM001");
        assert_eq!(invocations(&log), 0);
        assert!(take_dialog().observed().is_empty());
        assert_eq!(length, 12345);
        assert!(out.iter().all(|byte| *byte == 0xAA));
        assert_eq!(report_count(&fixture.report(), "request connect"), 0);
        drop(std::fs::remove_file(&log));
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_complete_pwd_without_uid_no_schema_or_user_property_im001() {
    for schema in [SchemaSpec::None, SchemaSpec::Valid(SCHEMA)] {
        let log = temp_path("missing-uid-no-schema-invocations");
        let provider = format!("--mode ok --invocation-log \"{}\"", log.display());
        let fixture = Fixture::new(schema, Some(provider.as_str()));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        install([DialogOutcome::Cancel]);
        let mut out = [0xAAu8; 64];
        let mut length: SQLSMALLINT = 12345;

        let return_code = unsafe {
            let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
            SQLDriverConnect(
                dbc,
                window(1234),
                text.as_mut_ptr(),
                SQL_NTS_LEN,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut length,
                SQL_DRIVER_COMPLETE,
            )
        };

        assert_eq!(return_code, SQL_ERROR);
        expect_state(dbc, "IM001");
        assert_eq!(invocations(&log), 0);
        assert!(take_dialog().observed().is_empty());
        assert_eq!(length, 12345);
        assert!(out.iter().all(|byte| *byte == 0xAA));
        assert_eq!(report_count(&fixture.report(), "request connect"), 0);
        drop(std::fs::remove_file(&log));
        free_pair(env, dbc);
    }
}

#[test]
fn driver_connect_complete_dsn_pwd_without_uid_prompts() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    seed(
        &fixture.ini(),
        "Sales",
        &[("Server", "dsn-server"), ("PWD", "dsn-secret")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "dsn-server"),
        ("UID", "alice"),
        ("PWD", "dsn-secret"),
    ])]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "DSN=Sales;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let dialog = take_dialog();
    assert_eq!(dialog.observed().len(), 1);
    let plan = &dialog.observed()[0];
    assert_eq!(
        plan.values.get("Server").map(String::as_str),
        Some("dsn-server")
    );
    assert_eq!(
        plan.values.get("PWD").map(String::as_str),
        Some("dsn-secret")
    );
    assert_eq!(plan.editable_keys, vec!["UID".to_owned(), "PWD".to_owned()]);
    let echoed = text(&out);
    assert!(echoed.contains("DSN=Sales;"), "{echoed}");
    assert!(echoed.contains("UID=alice;"), "{echoed}");
    assert!(echoed.contains("PWD=dsn-secret;"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_schema_default_pwd_without_uid_does_not_prompt() {
    let fixture = Fixture::new(SchemaSpec::Valid(DEFAULT_PWD_SCHEMA), None);
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([DialogOutcome::Cancel]);
    let mut out = [0u8; 512];

    let (return_code, _) = connect_ansi(
        dbc,
        window(1234),
        "Server=db;",
        &mut out,
        SQL_DRIVER_COMPLETE,
    );

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        take_dialog().observed().is_empty(),
        "a schema-default password must not trigger the missing-UID prompt"
    );
    let echoed = text(&out);
    assert!(!echoed.contains("schema-default-pw"), "{echoed}");
    assert_eq!(report_count(&fixture.report(), "request connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn driver_connect_complete_pwd_without_uid_28000_no_second_prompt() {
    let fixture = Fixture::new(SchemaSpec::Valid(PASSWORD_SCHEMA), None);
    fixture.sidecar.set_mode("fail");
    fixture.sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    install([submit(&[
        ("Server", "db"),
        ("UID", "user"),
        ("PWD", "secret-pw"),
    ])]);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = unsafe {
        let mut text = b"Server=db;PWD=secret-pw;\0".to_vec();
        SQLDriverConnect(
            dbc,
            window(1234),
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };

    assert_eq!(return_code, SQL_ERROR);
    expect_state(dbc, "28000");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(
        take_dialog().observed().len(),
        1,
        "a 28000 after the prompt must not prompt again"
    );
    assert_eq!(
        report_count(&fixture.report(), "request connect"),
        1,
        "the 28000 retry-once must not run after the missing-UID prompt"
    );
    free_pair(env, dbc);
}
