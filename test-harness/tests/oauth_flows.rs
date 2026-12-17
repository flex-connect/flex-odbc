//! SDK conformance: OAuth2 connect wiring and SQLSTATE mapping.
//!
//! These tests drive the linked SDK against the mock sidecar's auth modes and
//! the scripted OIDC transport and browser seams. There is no SQL Server
//! capture; the frozen contract in `docs/test-specs/phase-8/oauth-flows.md` is
//! the oracle. Every test mutates process globals (the seams, `MOCK_SIDECAR_*`,
//! the token cache), so the suite runs single-threaded.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flex_odbc::odbc::auth::{
    DiscoveryMode, RecordedHttpPolicy, RecordedProxyPolicy, RecordedTlsPolicy, ScriptedBrowser,
    ScriptedCustomSchemeLauncher, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter,
    ScriptedDiscoveryClock, ScriptedTransport, TokenMode, clear_token_cache,
    install_scripted_browser, install_scripted_custom_scheme_launcher,
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    install_scripted_discovery_clock, install_scripted_token_clock, install_scripted_transport,
    take_scripted_browser, take_scripted_custom_scheme_launcher, take_scripted_device_code_clock,
    take_scripted_device_code_presenter, take_scripted_discovery_clock, take_scripted_token_clock,
    take_scripted_transport,
};
use flex_odbc::platform::registry;
use flex_odbc::setup_engine::engine::take_scripted_dialog;
use flex_odbc::setup_engine::engine::{DialogOutcome, ScriptedDialog, install_scripted_dialog};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

const SETUP_SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string"}
    ]
  }]
}"#;

fn fixture(mode: &str) -> SidecarConfig {
    let sidecar = SidecarConfig::new(Path::new(MOCK));
    sidecar.set_mode(mode);
    sidecar
}

/// The test/deployment override for the protected OAuth2 cache directory.
const OAUTH_CACHE_ROOT: &str = "FLEX_ODBC_OAUTH_CACHE_ROOT";

/// The test-only HKCU-relative root for custom-scheme registration.
const SCHEME_ROOT: &str = "FLEX_ODBC_SCHEME_ROOT";

/// The mock sidecar's exact OAuth2 discovery-document URL
/// (`OAuth2Provider.discovery_url`).
const SIDECAR_DISCOVERY_URL: &str = "MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL";

/// The mock sidecar's device authorization endpoint
/// (`OAuth2Provider.device_authorization_endpoint`).
const SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT: &str =
    "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT";

/// The mock sidecar's `OAuth2Provider.token_response_fields` knobs.
const TOKEN_RESPONSE_ACCESS_TOKEN: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN";
const TOKEN_RESPONSE_TOKEN_TYPE: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_TOKEN_TYPE";
const TOKEN_RESPONSE_EXPIRES_IN: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRES_IN";
const TOKEN_RESPONSE_REFRESH_TOKEN: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN";
const TOKEN_RESPONSE_SCOPE: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_SCOPE";
const TOKEN_RESPONSE_EXPIRY_MODE: &str = "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRY_MODE";

/// The non-default JSON keys `TokenMode::RenamedFields` emits. The sidecar map
/// must name exactly these for the host to parse the scripted reply.
const RENAMED_ACCESS_TOKEN: &str = "renamed_access_token";
const RENAMED_TOKEN_TYPE: &str = "renamed_token_type";
const RENAMED_EXPIRES_IN: &str = "renamed_expires_in";
const RENAMED_REFRESH_TOKEN: &str = "renamed_refresh_token";
const RENAMED_SCOPE: &str = "renamed_scope";

/// Clears the process-global seams and points the protected store at a
/// throwaway directory before and after a test.
struct Seams {
    cache_root: Option<tempfile::TempDir>,
    /// The HKCU-relative scheme registration root this test installed.
    scheme_root: Option<String>,
}

impl Drop for Seams {
    fn drop(&mut self) {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_custom_scheme_launcher();
        let _ = take_scripted_dialog();
        let _ = take_scripted_discovery_clock();
        let _ = take_scripted_token_clock();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        clear_token_cache();
        let _dir = self.cache_root.take();
        // SAFETY: the suite runs with `--test-threads=1`.
        unsafe { std::env::remove_var(OAUTH_CACHE_ROOT) };
        if let Some(root) = self.scheme_root.take() {
            let _ = registry::delete(registry::Root::CurrentUser, &root);
        }
        // SAFETY: the suite runs with `--test-threads=1`.
        unsafe { std::env::remove_var(SCHEME_ROOT) };
    }
}

fn begin() -> Seams {
    let _ = take_scripted_transport();
    let _ = take_scripted_browser();
    let _ = take_scripted_custom_scheme_launcher();
    let _ = take_scripted_dialog();
    let _ = take_scripted_discovery_clock();
    let _ = take_scripted_token_clock();
    let _ = take_scripted_device_code_presenter();
    let _ = take_scripted_device_code_clock();
    clear_token_cache();
    let cache_root = tempfile::tempdir().expect("a throwaway cache root");
    // SAFETY: the suite runs with `--test-threads=1`.
    unsafe { std::env::set_var(OAUTH_CACHE_ROOT, cache_root.path()) };
    Seams {
        cache_root: Some(cache_root),
        scheme_root: None,
    }
}

/// A `begin()` that also points custom-scheme registration at a throwaway
/// HKCU-relative root, removed on drop.
fn begin_with_scheme_root(unique: &str) -> Seams {
    let mut seams = begin();
    let root = format!("Software\\flex-odbc-tests\\{unique}");
    // SAFETY: the suite runs with `--test-threads=1`.
    unsafe { std::env::set_var(SCHEME_ROOT, &root) };
    seams.scheme_root = Some(root);
    seams
}

/// A throwaway cache root whose files a persistence test inspects.
struct CacheRoot {
    dir: tempfile::TempDir,
}

impl CacheRoot {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("cache root");
        // SAFETY: the suite runs with `--test-threads=1`.
        unsafe { std::env::set_var(OAUTH_CACHE_ROOT, dir.path()) };
        Self { dir }
    }

    /// The protected `.bin` files, in name order.
    fn files(&self) -> Vec<std::path::PathBuf> {
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(self.dir.path())
            .expect("the cache directory")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(std::ffi::OsStr::to_str) == Some("bin"))
            .collect();
        files.sort();
        files
    }

    fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for file in self.files() {
            bytes.extend(std::fs::read(file).expect("a protected file"));
        }
        bytes
    }
}

impl Drop for CacheRoot {
    fn drop(&mut self) {
        // SAFETY: the suite runs with `--test-threads=1`.
        unsafe { std::env::remove_var(OAUTH_CACHE_ROOT) };
    }
}

fn browser() -> Arc<ScriptedBrowser> {
    install_scripted_browser(ScriptedBrowser::new())
}

fn transport() -> Arc<ScriptedTransport> {
    install_scripted_transport(ScriptedTransport::new())
}

/// `SQLDriverConnect`. A prompting mode needs a non-null window handle.
fn connect(dbc: SQLHDBC, completion: SQLUSMALLINT, text: &str) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 4096];
    let mut length: SQLSMALLINT = 0;
    let window: SQLHWND = if completion == SQL_DRIVER_NOPROMPT {
        std::ptr::null_mut()
    } else {
        1234 as SQLHWND
    };
    // SAFETY: the input is NUL-terminated, the output is writable for its
    // length, and the window handle is an opaque non-null value.
    unsafe {
        SQLDriverConnect(
            dbc,
            window,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as SQLSMALLINT,
            &mut length,
            completion,
        )
    }
}

fn sql_connect(dbc: SQLHDBC, server: &str) -> SQLRETURN {
    let mut server = server.as_bytes().to_vec();
    server.push(0);
    // SAFETY: the buffer is NUL-terminated; user and authentication are null.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
        )
    }
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn count(report: &str, needle: &str) -> usize {
    report.lines().filter(|line| *line == needle).count()
}

/// The real Unix-seconds clock. The protected store's write-time prune uses
/// file mtimes, so the injected clock starts at the real time and advances.
fn real_unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time")
        .as_secs()
}

/// An explicit client-credentials configuration with a unique cache partition.
fn client_credentials(unique: &str) -> String {
    format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=client-{unique};\
         OAuth2ClientSecret=client-secret-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// An explicit authorization-code configuration with unique endpoints.
fn authorization_code(unique: &str) -> String {
    format!(
        "OAuth2ClientId=client-{unique};\
         OAuth2AuthorizationEndpoint=https://authorize-{unique}.invalid/authorize;\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000;\
         OAuth2InteractiveTimeoutMs=2000"
    )
}

/// A client-credentials configuration whose endpoints come from discovery:
/// a unique issuer and no explicit token endpoint.
fn discovered(unique: &str) -> String {
    format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=discovered-{unique};\
         OAuth2ClientSecret=discovered-secret-{unique};\
         OAuth2Issuer=https://issuer-{unique}.invalid;\
         OAuth2HttpTimeoutMs=2000"
    )
}

fn install_provider(sidecar: &SidecarConfig, suffix: &str) {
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
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_SCOPE",
        &format!("sidecar-scope-{suffix}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("sidecar-client-{suffix}"),
    );
    // The exact discovery URL and device endpoint are optional provider fields.
    // The issuer's well-known URL keeps the document issuer matched should a
    // caller ever fetch it.
    sidecar.set_env(
        SIDECAR_DISCOVERY_URL,
        &format!("https://issuer-{suffix}.invalid/.well-known/openid-configuration"),
    );
    sidecar.set_env(
        SIDECAR_DEVICE_AUTHORIZATION_ENDPOINT,
        &format!("https://device-{suffix}.invalid/device"),
    );
}

/// A sidecar provider whose only OAuth2 metadata is an exact discovery URL: no
/// endpoints and no issuer, so discovery is the only way the flow can resolve.
fn discovery_provider(sidecar: &SidecarConfig, url: &str) {
    sidecar.set_env(SIDECAR_DISCOVERY_URL, url);
}

/// Point the sidecar provider's token-response map at the non-default keys the
/// `RenamedFields` fixture emits, with the given expiry interpretation.
fn renamed_field_provider(sidecar: &SidecarConfig, expiry_mode: &str) {
    sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, RENAMED_ACCESS_TOKEN);
    sidecar.set_env(TOKEN_RESPONSE_TOKEN_TYPE, RENAMED_TOKEN_TYPE);
    sidecar.set_env(TOKEN_RESPONSE_EXPIRES_IN, RENAMED_EXPIRES_IN);
    sidecar.set_env(TOKEN_RESPONSE_REFRESH_TOKEN, RENAMED_REFRESH_TOKEN);
    sidecar.set_env(TOKEN_RESPONSE_SCOPE, RENAMED_SCOPE);
    sidecar.set_env(TOKEN_RESPONSE_EXPIRY_MODE, expiry_mode);
}

/// A literal pre-acquired token with a fully valid explicit client-credentials
/// configuration: only the sidecar's token-response map can fail this connect.
fn literal_token_with_valid_config(unique: &str) -> String {
    format!(
        "OAuth2AccessToken=literal-{unique};\
         OAuth2Preset=client_credentials;\
         OAuth2ClientId=invalid-map-{unique};\
         OAuth2ClientSecret=invalid-map-secret-{unique};\
         OAuth2TokenEndpoint=https://token-invalid-map-{unique}.invalid/token;\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// An invalid sidecar token-response map must fail closed with `IM001` before
/// any token request, even when a literal access token means no response would
/// be parsed.
fn assert_invalid_field_map(
    transport: &ScriptedTransport,
    unique: &str,
    configure: impl Fn(&SidecarConfig),
) {
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, unique);
    configure(&sidecar);
    let text = literal_token_with_valid_config(unique);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_ERROR,
        "{unique}: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", unique);
    assert!(
        transport.requests().is_empty(),
        "{unique}: an invalid map must fail before any request: {:?}",
        transport.requests()
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_and_sqlconnect_never_launch_the_browser() {
    let _seams = begin();
    let browser = browser();
    let _transport = transport();

    // NOPROMPT with explicit authorization-code configuration.
    {
        let sidecar = fixture("auth-both");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &authorization_code("a-noprompt")),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "noprompt without a token");
        free_pair(env, dbc);
        drop(sidecar);
    }

    // SQLConnect never prompts either; the sidecar requires OAuth2 and the
    // host must refuse the interactive flow.
    {
        let sidecar = fixture("auth-both");
        sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
        install_provider(&sidecar, "sqlconnect");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(sql_connect(dbc, "mock"), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "sqlconnect without a token");
        free_pair(env, dbc);
        drop(sidecar);
    }

    assert!(
        browser.launched().is_empty(),
        "a browser was launched: {:?}",
        browser.launched()
    );
}

#[test]
fn complete_modes_launch_the_browser_once() {
    let _seams = begin();

    let sidecar = fixture("auth-both");
    let schema = sidecar.dir().join("setup-schema.json");
    std::fs::write(&schema, SETUP_SCHEMA).expect("write the setup schema");
    sidecar.set_setup(Some(&schema), None);

    for completion in [
        SQL_DRIVER_PROMPT,
        SQL_DRIVER_COMPLETE,
        SQL_DRIVER_COMPLETE_REQUIRED,
    ] {
        let browser = browser();
        let _transport = transport();
        install_scripted_dialog(ScriptedDialog::new([DialogOutcome::Submit {
            dsn: None,
            values: BTreeMap::new(),
        }]));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let text = authorization_code(&format!("mode-{completion}"));
        assert_eq!(
            connect(dbc, completion, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(
            browser.launched().len(),
            1,
            "completion mode {completion} must launch the browser once"
        );
        let _ = take_scripted_dialog();
        free_pair(env, dbc);
    }
    drop(sidecar);
}

#[test]
fn noprompt_with_a_cached_unexpired_token_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = client_credentials("a-cached");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        1,
        "the second connect must reuse the cached token"
    );
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_a_silent_refresh_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = "OAuth2RefreshToken=seed-refresh-token;\
         OAuth2ClientId=refresh-client;\
         OAuth2TokenEndpoint=https://refresh.invalid/token;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
    assert!(requests[0].has_field("refresh_token"));
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_client_credentials_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-cc")),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));
    assert_eq!(requests[0].field("client_id"), Some("client-a-cc"));
    assert_eq!(requests[0].field("scope"), Some("scope-a-cc"));
    assert!(requests[0].has_basic_authorization);
    assert!(browser.launched().is_empty());
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn noprompt_with_a_pre_acquired_token_connects() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=pre-acquired"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        transport.requests().is_empty(),
        "a pre-acquired token must not contact the network"
    );
    assert!(browser.launched().is_empty());
    assert_eq!(count(&sidecar.reported(), "auth oauth2"), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_required_oauth2_selects_oauth2_with_provider_metadata() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    install_provider(&sidecar, "required");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    // No application family key: the sidecar's provider drives the flow.
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, "Server=provider"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(browser.launched().len(), 1);
    let authorization_url = &browser.launched()[0].url;
    assert!(
        authorization_url.contains("scope=sidecar-scope-required"),
        "{authorization_url}"
    );
    assert!(
        authorization_url.contains("client_id=sidecar-client-required"),
        "{authorization_url}"
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url, "https://token-required.invalid/token",
        "the sidecar token endpoint must be used"
    );
    assert_eq!(
        requests[0].field("client_id"),
        Some("sidecar-client-required")
    );
    assert_eq!(count(&sidecar.reported(), "auth oauth2"), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn explicit_oauth2_keys_win_over_sidecar_provider_defaults() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "defaults");

    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=explicit-client;\
         OAuth2ClientSecret=explicit-secret;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2Scope=explicit-scope;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://explicit.invalid/token");
    assert_eq!(requests[0].field("client_id"), Some("explicit-client"));
    assert_eq!(requests[0].field("scope"), Some("explicit-scope"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_fills_only_absent_client_id_scope_and_endpoints() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "fills");

    // The explicit token endpoint and secret win; the sidecar supplies only the
    // absent client id and scope.
    let text = "OAuth2Preset=client_credentials;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2ClientSecret=explicit-secret;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://explicit.invalid/token");
    assert_eq!(requests[0].field("client_id"), Some("sidecar-client-fills"));
    assert_eq!(requests[0].field("scope"), Some("sidecar-scope-fills"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn client_secret_refresh_token_and_code_verifier_never_come_from_the_sidecar() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "nosecret");

    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=explicit-client;\
         OAuth2ClientSecret=explicit-client-secret;\
         OAuth2TokenEndpoint=https://explicit.invalid/token;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    // The provider carries no secret, refresh token, or verifier field, and the
    // request carries none the application did not supply.
    assert!(!requests[0].has_field("refresh_token"));
    assert!(!requests[0].has_field("code_verifier"));
    assert_eq!(requests[0].field("client_id"), Some("explicit-client"));
    assert!(requests[0].has_basic_authorization);

    let report = sidecar.reported();
    assert!(!report.contains("explicit-client-secret"), "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn explicit_oauth2_family_not_accepted_by_the_sidecar_is_28000() {
    let _seams = begin();
    let sidecar = fixture("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=rejected-token"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "explicit oauth2 rejected");
    let report = sidecar.reported();
    assert_eq!(count(&report, "request connect"), 1, "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn connect_sends_one_access_token_and_no_refresh_or_client_secret() {
    let _seams = begin();
    let sidecar = fixture("auth-record");
    let text = "OAuth2AccessToken=only-access-token;\
         OAuth2RefreshToken=unused-refresh-token;\
         OAuth2ClientSecret=unused-client-secret";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = sidecar.reported();
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    assert_eq!(
        report
            .lines()
            .filter(|line| line.starts_with("auth "))
            .count(),
        1,
        "exactly one auth material must be sent: {report}"
    );
    assert!(!report.contains("only-access-token"), "{report}");
    assert!(!report.contains("unused-refresh-token"), "{report}");
    assert!(!report.contains("unused-client-secret"), "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn token_rejected_after_connect_is_28000_on_that_call() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    sidecar.set_env("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000");
    let text = client_credentials("a-late");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(transport.token_requests().len(), 1);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut query = b"SELECT 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(&mut query), SQL_NTS_LEN as SQLINTEGER),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "late token rejection");
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // The rejected token was evicted, so a new connect acquires a fresh one.
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        2,
        "the new connect must refresh the rejected token"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn interactive_consent_callback_completes_the_connect() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(
            dbc,
            SQL_DRIVER_COMPLETE,
            &authorization_code("a-interactive")
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(browser.launched().len(), 1);
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].field("grant_type"), Some("authorization_code"));
    assert!(requests[0].has_field("code"));
    assert!(requests[0].has_field("code_verifier"));
    let redirect = requests[0].field("redirect_uri").expect("redirect uri");
    assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
    assert!(redirect.ends_with("/callback"), "{redirect}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn interactive_timeout_is_hy008_end_to_end() {
    let _seams = begin();
    let browser = install_scripted_browser(ScriptedBrowser::silent());
    let _transport = transport();
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = authorization_code("a-timeout").replace(
        "OAuth2InteractiveTimeoutMs=2000",
        "OAuth2InteractiveTimeoutMs=200",
    );
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "interactive timeout");
    assert_eq!(browser.launched().len(), 1);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn access_denied_is_28000_end_to_end() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::AccessDenied));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &authorization_code("a-denied")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "access_denied");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn non_bearer_token_type_is_hy000_end_to_end() {
    let _seams = begin();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::NonBearerType));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-nonbearer")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "non-Bearer token type");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn malformed_token_response_reports_hy000_via_diag_rec() {
    let _seams = begin();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::MalformedToken));
    let sidecar = fixture("auth-both");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &client_credentials("a-malformed")),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "malformed token");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn oauth2_secrets_never_appear_in_reports_or_diagnostics() {
    let _seams = begin();
    let sidecar = fixture("auth-reject");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_FAMILY", "oauth2");
    let sentinel = "SENTINEL-oauth2-secret-7f3a";
    let text = format!("OAuth2AccessToken={sentinel};OAuth2ClientSecret={sentinel}-client");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "rejected sentinel token");
    let diagnostics_text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(!diagnostics_text.contains(sentinel), "{diagnostics_text}");
    let report = sidecar.reported();
    assert!(!report.contains(sentinel), "{report}");
    assert_eq!(count(&report, "auth oauth2"), 1, "{report}");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn discovery_ttl_is_enforced_end_to_end() {
    let _seams = begin();
    let clock = install_scripted_discovery_clock(ScriptedDiscoveryClock::new());
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = discovered("ttl");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.discovery_requests().len(),
        1,
        "two connects within the TTL must share one discovery GET"
    );

    clock.advance(Duration::from_secs(300));
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.discovery_requests().len(),
        2,
        "the stale entry must be re-fetched exactly once"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn expired_discovery_refetch_failure_is_08001_end_to_end() {
    let _seams = begin();
    let clock = install_scripted_discovery_clock(ScriptedDiscoveryClock::new());
    let transport = install_scripted_transport(
        ScriptedTransport::new().discovery(DiscoveryMode::SuccessThenNetworkFailure),
    );
    let sidecar = fixture("auth-record");
    let text = discovered("expired");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    clock.advance(Duration::from_secs(301));
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "expired discovery refetch");
    assert_eq!(
        transport.discovery_requests().len(),
        2,
        "the first GET succeeds and the expiry re-fetch is the second"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn token_transport_failure_refetches_discovery_but_surfaces_08001() {
    let _seams = begin();
    let first = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Timeout));
    let sidecar = fixture("auth-record");
    let text = discovered("token-failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "token transport failure");
    assert_eq!(
        first.discovery_requests().len(),
        2,
        "the token 08001 must trigger exactly one metadata re-fetch"
    );
    assert_eq!(
        first.token_requests().len(),
        1,
        "the token request must not be retried"
    );

    // The refreshed metadata is fresh and reused: a later connect issues no
    // discovery GET and completes against a succeeding token endpoint.
    let refreshed = transport();
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        refreshed.discovery_requests().is_empty(),
        "the refreshed metadata must be reused: {:?}",
        refreshed.discovery_requests()
    );
    free_pair(env, dbc);
    drop(sidecar);
}

// --- Mid-session refresh (Phase 8, ADR 0009 decision 6) --------------------

const WAIT: Duration = Duration::from_secs(2);

/// A client configuration with a refresh token but no pre-acquired access
/// token, so `connect` runs the `refresh_token` grant.
fn refresh_connection(unique: &str) -> String {
    format!(
        "OAuth2RefreshToken=seed-refresh-{unique};\
         OAuth2ClientId=refresh-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// A pre-acquired access token plus a refresh token for the mid-session path.
fn access_and_refresh_connection(unique: &str, access: &str, refresh: &str) -> String {
    format!(
        "OAuth2AccessToken={access};\
         OAuth2RefreshToken={refresh};\
         OAuth2ClientId=refresh-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

fn statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    stmt
}

fn exec(stmt: SQLHSTMT) -> SQLRETURN {
    let mut text = b"SELECT 1\0".to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER)
}

fn set_query_timeout(stmt: SQLHSTMT, seconds: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and an integer attribute passes the
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, seconds as SQLPOINTER, 0) }
}

/// Wait (bounded) until the mock's report contains `line`.
fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if config.reported().lines().any(|entry| entry == line) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "the mock never reported {line:?}; report:\n{}",
        config.reported()
    );
}

fn wait_exited(pid: u32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if process_exited(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the sidecar did not exit");
}

#[test]
fn rejected_token_refreshes_and_retries_once_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh");
    let text = refresh_connection("refresh-retry");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        1,
        "the connect token grant"
    );

    let stmt = statement(dbc);
    assert_eq!(
        exec(stmt),
        SQL_SUCCESS,
        "a refreshed retry succeeds: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let requests = transport.token_requests();
    assert_eq!(requests.len(), 2, "one mid-session refresh acquisition");
    assert_eq!(requests[1].field("grant_type"), Some("refresh_token"));
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 2, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");
    assert_eq!(count(&report, "refresh_auth replaced"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_without_the_capability_sees_todays_behavior() {
    let _seams = begin();
    let sidecar = fixture("auth-reject-no-refresh");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(
            dbc,
            SQL_DRIVER_NOPROMPT,
            "OAuth2AccessToken=no-refresh-gate"
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "no refresh capability");

    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(
        count(&report, "request refresh_auth"),
        0,
        "a sidecar without the bit must never receive the frame: {report}"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn second_rejection_is_not_retried() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh");
    sidecar.set_env("MOCK_SIDECAR_AUTH_REJECT_COUNT", "2");
    let text = refresh_connection("refresh-twice");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "second rejection");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request exec_direct"),
        2,
        "exactly one retry: {report}"
    );
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_rejection_is_28000() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-reject");
    let text = refresh_connection("refresh-reject");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "refresh rejected");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");
    assert_eq!(count(&report, "refresh_auth replaced"), 0, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn malformed_refresh_reply_is_hy000() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-malformed");
    let text = refresh_connection("refresh-malformed");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "malformed refresh reply");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_hang_is_08s01_and_reaps_the_sidecar() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-hang");
    let text = refresh_connection("refresh-hang");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let pid = sidecar.read_pid();
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(
        set_query_timeout(stmt, 1),
        SQL_SUCCESS,
        "a one-second query deadline"
    );
    let started = Instant::now();
    assert_eq!(exec(stmt), SQL_ERROR);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the refresh deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "08S01", "refresh hang");

    assert_eq!(transport.token_requests().len(), 2);
    wait_exited(pid);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_token_is_never_in_the_mock_report_or_diagnostics() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-reject");
    let access = "SENTINEL-access-5c1d";
    let refresh = "SENTINEL-refresh-9a42";
    let text = access_and_refresh_connection("refresh-sentinel", access, refresh);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "redacted refresh");

    assert_eq!(
        transport.token_requests().len(),
        1,
        "one mid-session refresh acquisition"
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request refresh_auth"),
        1,
        "the mid-session frame was sent: {report}"
    );
    assert!(!report.contains(access), "{report}");
    assert!(!report.contains(refresh), "{report}");
    let statement_diagnostics = diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        !statement_diagnostics.contains(access),
        "{statement_diagnostics}"
    );
    assert!(
        !statement_diagnostics.contains(refresh),
        "{statement_diagnostics}"
    );
    let connection_diagnostics = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        !connection_diagnostics.contains(access),
        "{connection_diagnostics}"
    );
    assert!(
        !connection_diagnostics.contains(refresh),
        "{connection_diagnostics}"
    );
    let tail = sidecar.stderr_tail();
    assert!(
        tail.contains("grpc listening on"),
        "the stderr capture is live: {tail:?}"
    );
    assert!(!tail.contains(access), "{tail}");
    assert!(!tail.contains(refresh), "{tail}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn cancel_during_refresh_is_hy008() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-refresh-cancel");
    let text = refresh_connection("refresh-cancel");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || {
        let stmt = stmt_token as SQLHSTMT;
        exec(stmt)
    });
    wait_for_report(&sidecar, "request refresh_auth");
    assert_eq!(
        cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the connection cancel is acknowledged"
    );
    assert_eq!(
        thread.join().expect("the exec_direct thread finishes"),
        SQL_ERROR,
        "the canceled operation fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY008", "cancel during refresh");

    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request exec_direct"),
        1,
        "a canceled operation is never retried: {report}"
    );
    assert_eq!(count(&report, "refresh_auth replaced"), 0, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

/// A connection with a pre-acquired access token and a refresh token, so a
/// mid-session rejection runs the refresh grant but connect makes no token
/// request.
fn stalled_refresh_connection(unique: &str, timeout_ms: u64) -> String {
    format!(
        "OAuth2AccessToken=stalled-access-{unique};\
         OAuth2RefreshToken=stalled-refresh-{unique};\
         OAuth2ClientId=stalled-{unique};\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs={timeout_ms}"
    )
}

#[test]
fn cancel_during_stalled_token_exchange_is_hy008_and_sends_no_refresh() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-refresh");
    let text = stalled_refresh_connection("stalled-cancel", 5000);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        transport.token_requests().is_empty(),
        "the pre-acquired token skips the connect-time grant"
    );

    let stmt = statement(dbc);
    let stmt_token = stmt as usize;
    let started = Instant::now();
    let exec_thread = std::thread::spawn(move || exec(stmt_token as SQLHSTMT));

    // Wait until the stalled refresh POST is on the wire.
    let deadline = Instant::now() + WAIT;
    while transport.token_requests().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the stalled token POST never started"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the host-side acquisition cancel is accepted"
    );
    assert_eq!(
        exec_thread.join().expect("the exec_direct thread finishes"),
        SQL_ERROR,
        "the canceled operation fails"
    );
    assert!(
        started.elapsed() < WAIT,
        "the cancel wins within the bound, took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY008",
        "cancel during the stalled token exchange",
    );
    let connection_diagnostics = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        connection_diagnostics.starts_with("no diagnostic record"),
        "the another-thread cancel posts no DBC diagnostic: {connection_diagnostics}"
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request refresh_auth"),
        0,
        "no refresh_auth frame follows the cancel: {report}"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn connect_cancel_during_a_stalled_token_exchange_is_hy008_on_the_dbc() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-material-only");
    let text = client_credentials("connect-stalled-cancel");

    let env = alloc_env();
    let dbc = alloc_connect(env);

    let dbc_token = dbc as usize;
    let started = Instant::now();
    let connect_thread =
        std::thread::spawn(move || connect(dbc_token as SQLHDBC, SQL_DRIVER_NOPROMPT, &text));

    // Wait until the stalled connect-time token POST is on the wire.
    let deadline = Instant::now() + WAIT;
    while transport.token_requests().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the stalled connect-time token POST never started"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the host-side connect cancel is accepted"
    );
    assert_eq!(
        connect_thread.join().expect("the connect thread finishes"),
        SQL_ERROR,
        "the canceled connect fails"
    );
    assert!(
        started.elapsed() < WAIT,
        "the cancel aborts the stalled connect within the bound, took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY008",
        "cancel during the connect-time token exchange",
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request connect"),
        0,
        "the canceled connect sends no connect frame: {report}"
    );
    assert_eq!(
        count(&report, "request auth_config"),
        0,
        "the explicit endpoint needs no auth_config: {report}"
    );

    free_pair(env, dbc);
    drop(sidecar);
}

/// A device-code connect whose token poll stalls is the same host-side
/// acquisition cancel: `HY008` on the DBC and no discovery re-fetch, even
/// though the token endpoint came from discovery (F7).
#[test]
fn connect_cancel_during_a_stalled_device_poll_is_hy008_without_a_refetch() {
    let _seams = begin();
    let _browser = browser();
    let _presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
    let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-record");
    let unique = "device-stalled-cancel";
    let text = format!(
        "OAuth2Flow=device_code;\
         OAuth2ClientId=client-{unique};\
         OAuth2DeviceAuthorizationEndpoint=https://device-{unique}.invalid/device;\
         OAuth2DiscoveryUrl=https://issuer-{unique}.invalid/oidc-config;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=5000"
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let dbc_token = dbc as usize;
    let started = Instant::now();
    let connect_thread =
        std::thread::spawn(move || connect(dbc_token as SQLHDBC, SQL_DRIVER_COMPLETE, &text));

    // Wait until the stalled device-grant token poll is on the wire; the
    // device authorization POST carries no `grant_type`.
    let deadline = Instant::now() + WAIT;
    while !transport.requests().iter().any(|request| {
        request.field("grant_type") == Some("urn:ietf:params:oauth:grant-type:device_code")
    }) {
        assert!(
            Instant::now() < deadline,
            "the stalled device token poll never started"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        cancel_handle(SQL_HANDLE_DBC, dbc),
        SQL_SUCCESS,
        "the host-side connect cancel is accepted"
    );
    assert_eq!(
        connect_thread.join().expect("the connect thread finishes"),
        SQL_ERROR,
        "the canceled connect fails"
    );
    assert!(
        started.elapsed() < WAIT,
        "the cancel aborts the stalled device poll within the bound, took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY008",
        "cancel during the stalled device token poll",
    );
    let discoveries = transport.discovery_requests();
    assert_eq!(
        discoveries.len(),
        1,
        "a canceled device poll runs no discovery re-fetch: {discoveries:?}"
    );
    assert_eq!(
        count(&sidecar.reported(), "request connect"),
        0,
        "the canceled connect sends no connect frame"
    );

    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn stalled_token_exchange_is_28000_after_one_deadline() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-refresh");
    let text = stalled_refresh_connection("stalled-deadline", 400);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    let started = Instant::now();
    assert_eq!(exec(stmt), SQL_ERROR);
    let elapsed = started.elapsed();
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "28000", "a stalled token exchange");
    assert!(
        elapsed >= Duration::from_millis(300) && elapsed < WAIT,
        "one configured deadline bounds the exchange, took {elapsed:?}"
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1, "one mid-session acquisition");
    assert_eq!(
        requests[0].timeout,
        Duration::from_millis(400),
        "the exchange carries the one configured deadline"
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request refresh_auth"),
        0,
        "a timed-out acquisition sends no refresh_auth frame: {report}"
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn refresh_closed_connection_is_08003() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-refresh-closed");
    let text = refresh_connection("refresh-closed");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = statement(dbc);
    assert_eq!(exec(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "08003", "closed refresh target");

    assert_eq!(transport.token_requests().len(), 2);
    let report = sidecar.reported();
    assert_eq!(count(&report, "request exec_direct"), 1, "{report}");
    assert_eq!(count(&report, "request refresh_auth"), 1, "{report}");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
    drop(sidecar);
}

// --- The protected second-tier token store (ADR 0009 decision 6) ---

#[test]
fn persisted_authorization_code_token_is_reused_after_an_in_memory_miss() {
    let _seams = begin();
    let browser = browser();
    let transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let sidecar = fixture("auth-record");
    let root = CacheRoot::new();
    let text = authorization_code("persisted-reuse");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(transport.token_requests().len(), 1);
    assert_eq!(browser.launched().len(), 1);
    assert_eq!(root.files().len(), 1, "the acquisition persists one file");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // Clear the process-global in-memory tier: the next connect must load the
    // persisted entry through the store.
    clear_token_cache();
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        1,
        "the persisted token is reused with no new token request"
    );
    assert_eq!(
        browser.launched().len(),
        1,
        "the persisted token needs no second consent"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn persisted_token_refreshes_when_expired() {
    let _seams = begin();
    let _browser = browser();
    let transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let clock = install_scripted_token_clock(real_unix_now());
    let sidecar = fixture("auth-record");
    let root = CacheRoot::new();
    let text = authorization_code("persisted-expired");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(transport.token_requests().len(), 1);
    assert_eq!(root.files().len(), 1);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // Past the access token's expiry, a later connect refreshes.
    clock.advance(3601);
    clear_token_cache();
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 2, "the expired entry refreshes");
    assert_eq!(requests[1].field("grant_type"), Some("refresh_token"));
    assert!(requests[1].has_field("refresh_token"));
    assert_eq!(root.files().len(), 1, "the refresh rewrites the file");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn reactive_refresh_rewrites_the_persisted_entry() {
    let _seams = begin();
    let browser = browser();
    let transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let clock = install_scripted_token_clock(real_unix_now());
    let sidecar = fixture("auth-refresh");
    let root = CacheRoot::new();
    let text = authorization_code("persisted-reactive");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(transport.token_requests().len(), 1);
    assert_eq!(root.files().len(), 1);

    // The persisted entry expires; the reactive mid-session refresh runs at
    // this clock and rewrites the file with the rotated refresh token.
    clock.advance(3600);
    let stmt = statement(dbc);
    assert_eq!(
        exec(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 2, "one reactive refresh");
    assert_eq!(requests[1].field("grant_type"), Some("refresh_token"));
    assert_eq!(root.files().len(), 1, "the refresh rewrites the file");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // At the same clock the original entry is expired, but the rewritten one
    // is fresh: a later connect loads it with no token request.
    clear_token_cache();
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        transport.token_requests().len(),
        2,
        "the rewritten entry is reused"
    );
    assert_eq!(browser.launched().len(), 1, "no second consent");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // Past the refreshed token's expiry, the next connect refreshes with the
    // rotated refresh token written by the reactive path; the scripted
    // transport rejects any other token with `invalid_grant`.
    clock.advance(3601);
    clear_token_cache();
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 3, "the later connect refreshes");
    assert_eq!(requests[2].field("grant_type"), Some("refresh_token"));
    assert!(
        requests[2].has_field("refresh_token"),
        "the rotated refresh token is sent"
    );
    assert_eq!(root.files().len(), 1, "the refresh rewrites the file");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn invalid_grant_deletes_the_persisted_entry_before_reacquiring() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let clock = install_scripted_token_clock(real_unix_now());
    let sidecar = fixture("auth-record");
    let root = CacheRoot::new();
    let text = authorization_code("persisted-invalid-grant");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(root.files().len(), 1);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // The stored refresh token is now invalid at the token endpoint.
    clock.advance(3601);
    clear_token_cache();
    let _invalid =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::InvalidGrant));
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "invalid_grant fallback");
    assert!(
        root.files().is_empty(),
        "the persisted entry is deleted before the fallback"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn unusable_cache_root_does_not_fail_connect() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let sidecar = fixture("auth-record");
    let directory = tempfile::tempdir().expect("directory");
    let blocked = directory.path().join("not-a-directory");
    std::fs::write(&blocked, b"a regular file").expect("write the blocked root");
    // SAFETY: the suite runs with `--test-threads=1`.
    unsafe { std::env::set_var(OAUTH_CACHE_ROOT, &blocked) };

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(
            dbc,
            SQL_DRIVER_COMPLETE,
            &authorization_code("persisted-unusable-root")
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).starts_with("no diagnostic record"),
        "persistence failure posts no diagnostic: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn persisted_sentinel_token_is_absent_from_the_file_and_diagnostics() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let sidecar = fixture("auth-record");
    let root = CacheRoot::new();
    let text = authorization_code("persisted-sentinel");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(root.files().len(), 1);

    // The scripted transport's first success reply carries these tokens.
    let access = "scripted-access-1";
    let refresh = "scripted-refresh-1";
    let bytes = String::from_utf8_lossy(&root.bytes()).into_owned();
    let diagnostics_text = diagnostics(SQL_HANDLE_DBC, dbc);
    let report = sidecar.reported();
    for sentinel in [access, refresh] {
        assert!(
            !bytes.contains(sentinel),
            "the ciphertext carries {sentinel}"
        );
        assert!(
            !diagnostics_text.contains(sentinel),
            "a diagnostic carries {sentinel}: {diagnostics_text}"
        );
        assert!(
            !report.contains(sentinel),
            "the mock report carries {sentinel}"
        );
    }
    free_pair(env, dbc);
    drop(sidecar);
}

/// `SQLDriverConnect` with a literal pre-acquired access token and an optional
/// `OAuth2RedirectUri`, returning the return code and the DBC diagnostic.
fn preacquired_connect(env: SQLHENV, redirect_uri: Option<&str>) -> (SQLRETURN, String) {
    let dbc = alloc_connect(env);
    let mut text = String::from("OAuth2AccessToken=pre-acquired");
    if let Some(redirect_uri) = redirect_uri {
        text.push_str(";OAuth2RedirectUri=");
        text.push_str(redirect_uri);
    }
    let result = connect(dbc, SQL_DRIVER_NOPROMPT, &text);
    let report = diagnostics(SQL_HANDLE_DBC, dbc);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    (result, report)
}

/// A device-code configuration with unique endpoints and no redirect.
fn device_code(unique: &str) -> String {
    format!(
        "OAuth2Flow=device_code;\
         OAuth2ClientId=client-{unique};\
         OAuth2DeviceAuthorizationEndpoint=https://device-{unique}.invalid/device;\
         OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
         OAuth2Scope=scope-{unique};\
         OAuth2HttpTimeoutMs=2000"
    )
}

/// Write a foreign `shell\open\command` under the test scheme root so a
/// precheck sees a registration owned by another application.
fn write_foreign_scheme_registration(scheme: &str, command: &str) {
    let root = std::env::var(SCHEME_ROOT).expect("the test scheme root");
    let scheme_key = format!("{root}\\{scheme}");
    {
        let key = registry::create(registry::Root::CurrentUser, &scheme_key)
            .expect("create the scheme key");
        registry::write_string(&key, "", &format!("URL:{scheme}")).expect("write the URL value");
        registry::write_string(&key, "URL Protocol", "").expect("write URL Protocol");
    }
    let command_key = format!("{scheme_key}\\shell\\open\\command");
    let key = registry::create(registry::Root::CurrentUser, &command_key)
        .expect("create the shell command key");
    registry::write_string(&key, "", command).expect("write the foreign command");
}

#[test]
fn custom_scheme_redirect_accepts_path_absolute_private_scheme() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    let env = alloc_env();
    for redirect_uri in [
        "myapp:/callback",
        "com.example.app:/oauth2redirect",
        "my-app+1:/cb",
    ] {
        let (result, report) = preacquired_connect(env, Some(redirect_uri));
        assert_eq!(result, SQL_SUCCESS, "{redirect_uri}: {report}");
    }
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(sidecar);
}

#[test]
fn custom_scheme_redirect_rejects_authority_reserved_and_malformed_forms() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    let env = alloc_env();
    let over_long_uri = format!("myapp:/{}", "a".repeat(2048));
    let over_long_scheme = format!("{}:/cb", "a".repeat(65));
    for redirect_uri in [
        "myapp://callback".to_owned(),
        "myapp:/callback?x=1".to_owned(),
        "myapp:/callback#fragment".to_owned(),
        "http:/cb".to_owned(),
        "https:/cb".to_owned(),
        "file:/cb".to_owned(),
        "m:/cb".to_owned(),
        "myapp:/callb\u{e4}ck".to_owned(),
        over_long_uri,
        over_long_scheme,
    ] {
        let (result, report) = preacquired_connect(env, Some(&redirect_uri));
        assert_eq!(result, SQL_ERROR, "{redirect_uri}: {report}");
        assert!(report.starts_with("IM001:"), "{redirect_uri}: {report}");
    }
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(sidecar);
}

#[test]
fn loopback_default_and_grammar_are_unchanged_with_custom_schemes() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    let env = alloc_env();
    for redirect_uri in [
        None,
        Some("http://127.0.0.1:1234/callback"),
        Some("http://localhost/callback"),
        Some("http://[::1]:1234/callback"),
    ] {
        let (result, report) = preacquired_connect(env, redirect_uri);
        assert_eq!(result, SQL_SUCCESS, "{redirect_uri:?}: {report}");
    }
    for redirect_uri in ["https://127.0.0.1/callback", "http://example.com/callback"] {
        let (result, report) = preacquired_connect(env, Some(redirect_uri));
        assert_eq!(result, SQL_ERROR, "{redirect_uri}: {report}");
        assert!(report.starts_with("IM001:"), "{redirect_uri}: {report}");
    }
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(sidecar);
}

#[test]
fn custom_scheme_unregistered_is_im001_without_browser_launch() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-unregistered");
    let browser = browser();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri=myapp:/callback",
        authorization_code("a-unregistered")
    );
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "an unregistered custom scheme",
    );
    assert!(
        browser.launched().is_empty(),
        "the precheck must run before any browser launch"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn custom_scheme_foreign_registration_is_im001_without_browser_launch() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-foreign");
    write_foreign_scheme_registration("myapp", r#""C:\Program Files\Other\other.exe" "%1""#);
    let browser = browser();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri=myapp:/callback",
        authorization_code("a-foreign")
    );
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "a foreign custom-scheme registration",
    );
    assert!(
        browser.launched().is_empty(),
        "the precheck must run before any browser launch"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn custom_scheme_is_ignored_for_client_credentials_and_device_code() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
    let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
    let sidecar = fixture("auth-record");

    // Client credentials: the custom-scheme redirect is ignored, not validated.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri=myapp:/callback",
        client_credentials("a-cc-scheme")
    );
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert!(
        browser.launched().is_empty(),
        "client credentials must not launch a browser"
    );
    free_pair(env, dbc);

    // Device code: the custom-scheme redirect is ignored, not validated.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri=myapp:/callback",
        device_code("a-device-scheme")
    );
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(
        presenter.presented().len(),
        1,
        "the device code is presented once"
    );
    free_pair(env, dbc);

    let requests = transport.token_requests();
    assert!(
        requests
            .iter()
            .any(|request| request.field("grant_type") == Some("client_credentials")),
        "the client-credentials grant must run"
    );
    assert!(
        requests.iter().any(|request| request.field("grant_type")
            == Some("urn:ietf:params:oauth:grant-type:device_code")),
        "the device grant must run"
    );
    drop(sidecar);
}

/// Stage the callback helper beside the linked SDK (the test executable's
/// module directory) so `helper_path()` and the registration precheck see it.
fn stage_callback_helper() {
    let source = Path::new(MOCK)
        .parent()
        .expect("the mock sidecar's target directory")
        .join("flex-odbc-oauth-callback.exe");
    let directory = flex_odbc::platform::current_module_dir().expect("the test module directory");
    let destination = directory.join("flex-odbc-oauth-callback.exe");
    if destination != source {
        std::fs::copy(&source, &destination).expect("stage the callback helper");
    }
}

/// The private-use scheme the callback tests register.
///
/// The callback pipe name is a stable digest of the scheme, so a fixed scheme
/// would make two harness runs (concurrent worktrees) contend for one pipe.
/// The process id keeps each run's pipe private.
fn test_scheme() -> String {
    format!("myapp-{}", std::process::id())
}

/// Stage the helper and write the driver's per-user registration for `scheme`
/// under the test scheme root.
fn register_scheme(scheme: &str) {
    stage_callback_helper();
    flex_odbc::setup_engine::scheme::register(scheme).expect("register the test scheme");
}

#[test]
fn custom_scheme_connect_completes_through_the_registered_handler() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-connect");
    let custom_scheme = test_scheme();
    register_scheme(&custom_scheme);
    let launcher = install_scripted_custom_scheme_launcher(ScriptedCustomSchemeLauncher::helper());
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let redirect_uri = format!("{custom_scheme}:/callback");
    let text = format!(
        "{};OAuth2RedirectUri={redirect_uri}",
        authorization_code("a-custom-connect")
    );
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let records = launcher.launched();
    assert_eq!(records.len(), 1, "the launcher runs once");
    assert!(records[0].forwarded, "the callback reached the pipe");
    let requests = transport.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].field("redirect_uri"),
        Some(redirect_uri.as_str()),
        "the authorization request carries the custom-scheme redirect"
    );
    assert!(requests[0].has_field("code_verifier"));
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn custom_scheme_state_mismatch_is_28000_end_to_end() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-state");
    let custom_scheme = test_scheme();
    register_scheme(&custom_scheme);
    let _launcher = install_scripted_custom_scheme_launcher(
        ScriptedCustomSchemeLauncher::helper().with_state("not-the-state"),
    );
    let _transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri={custom_scheme}:/callback",
        authorization_code("a-custom-state")
    );
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "custom-scheme state mismatch");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn custom_scheme_timeout_is_hy008_end_to_end() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-timeout");
    let custom_scheme = test_scheme();
    register_scheme(&custom_scheme);
    let launcher = install_scripted_custom_scheme_launcher(ScriptedCustomSchemeLauncher::silent());
    let _transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri={custom_scheme}:/callback",
        authorization_code("a-custom-timeout").replace(
            "OAuth2InteractiveTimeoutMs=2000",
            "OAuth2InteractiveTimeoutMs=200",
        )
    );
    let started = Instant::now();
    assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY008",
        "custom-scheme consent timeout",
    );
    assert_eq!(launcher.launched().len(), 1, "the launcher runs once");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the consent bound is honored"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn custom_scheme_one_shot_rejects_a_second_callback() {
    let _seams = begin_with_scheme_root("oauth-custom-scheme-one-shot");
    let custom_scheme = test_scheme();
    register_scheme(&custom_scheme);
    let launcher = install_scripted_custom_scheme_launcher(
        ScriptedCustomSchemeLauncher::helper().second_callback(),
    );
    let _transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = format!(
        "{};OAuth2RedirectUri={custom_scheme}:/callback",
        authorization_code("a-custom-one-shot")
    );
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let records = launcher.launched();
    assert_eq!(records.len(), 1);
    assert!(
        records[0].forwarded,
        "the first callback completes the connect"
    );
    assert!(
        records[0].second_refused,
        "the host must refuse a second callback"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn oauth_callback_helper_forwards_the_uri_and_prints_nothing() {
    let _seams = begin_with_scheme_root("oauth-callback-helper-silent");
    let custom_scheme = test_scheme();
    register_scheme(&custom_scheme);
    let launcher = install_scripted_custom_scheme_launcher(ScriptedCustomSchemeLauncher::helper());
    let transport = transport();
    let sidecar = fixture("auth-record");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let redirect_uri = format!("{custom_scheme}:/callback");
    let text = format!(
        "{};OAuth2RedirectUri={redirect_uri}",
        authorization_code("a-helper-silent")
    );
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let records = launcher.launched();
    assert_eq!(records.len(), 1);
    assert!(records[0].forwarded, "the helper forwarded the URI");
    assert!(
        records[0].stdout.is_empty(),
        "the helper printed to stdout: {}",
        records[0].stdout
    );
    assert!(
        records[0].stderr.is_empty(),
        "the helper printed to stderr: {}",
        records[0].stderr
    );
    let requests = transport.token_requests();
    assert_eq!(
        requests[0].field("redirect_uri"),
        Some(redirect_uri.as_str()),
        "the forwarded URI reached the authorization request"
    );
    assert!(
        requests[0].has_field("code"),
        "the helper's synthetic code reached the token request"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

// --- Enterprise HTTP policy (system trust and proxy) ---

#[test]
fn system_trust_policy_reaches_the_transport() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-record");
    // The client-credentials flow with an issuer makes one discovery GET then
    // one token POST.
    let text = discovered("system-trust");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 2, "discovery then token: {requests:?}");
    assert_eq!(requests[0].method, "GET", "discovery must be first");
    assert_eq!(requests[1].method, "POST", "token request must follow");
    for request in &requests {
        // `RecordedTlsPolicy` has exactly one variant: no request can carry a
        // custom-root or otherwise relaxed TLS policy.
        assert_eq!(
            request.policy,
            RecordedHttpPolicy {
                tls: RecordedTlsPolicy::System,
                proxy: RecordedProxyPolicy::System,
            },
            "{}",
            request.url
        );
    }
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn supplied_ca_key_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-record");

    // A literal pre-acquired token would connect without any request, so the
    // failure is configuration-only, not a network or sidecar result.
    for extra in [
        "OAuth2CaFile=C:/does-not-exist.pem",
        "OAuth2CaCert=not-a-certificate",
        "OAuth2CaFile=C:/does-not-exist.pem;OAuth2CaCert=not-a-certificate",
    ] {
        let text = format!("OAuth2AccessToken=pre-acquired-ca;{extra}");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_ERROR,
            "{extra}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", extra);
        free_pair(env, dbc);
    }
    assert!(
        transport.requests().is_empty(),
        "a supplied CA key must fail before any discovery or token request"
    );
    drop(sidecar);
}

#[test]
fn explicit_proxy_policy_reaches_the_transport() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-record");
    let text = format!(
        "{};OAuth2Proxy=http://127.0.0.1:3128",
        discovered("proxy-explicit")
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 2, "discovery then token: {requests:?}");
    assert_eq!(requests[0].method, "GET", "discovery must be first");
    assert_eq!(requests[1].method, "POST", "token request must follow");
    for request in &requests {
        assert_eq!(
            request.policy,
            RecordedHttpPolicy {
                tls: RecordedTlsPolicy::System,
                proxy: RecordedProxyPolicy::Explicit {
                    host: "127.0.0.1".to_owned(),
                    port: 3128,
                },
            },
            "{}",
            request.url
        );
    }
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn https_proxy_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-record");

    // A literal pre-acquired token would connect without any request, so the
    // failure is configuration-only. An https proxy is deferred in v1.
    let text =
        "OAuth2AccessToken=pre-acquired-proxy;OAuth2Proxy=https://127.0.0.1:3128".to_string();

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "an https proxy");
    assert!(
        transport.requests().is_empty(),
        "an https proxy must fail before any discovery or token request"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn system_and_none_proxy_policies_reach_the_transport() {
    let _seams = begin();
    let sidecar = fixture("auth-record");

    // Each case makes exactly one (token) request with a unique cache
    // partition.
    let record = |extra: &str, unique: &str| {
        let transport = transport();
        let text = format!("{};{extra}", client_credentials(&format!("proxy-{unique}")));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let policies: Vec<RecordedProxyPolicy> = transport
            .requests()
            .into_iter()
            .map(|request| request.policy.proxy)
            .collect();
        free_pair(env, dbc);
        policies
    };

    assert_eq!(
        record("", "absent"),
        vec![RecordedProxyPolicy::System],
        "an absent OAuth2Proxy is the system policy"
    );
    assert_eq!(
        record("OAuth2Proxy=system", "system"),
        vec![RecordedProxyPolicy::System],
        "OAuth2Proxy=system selects the system policy"
    );
    assert_eq!(
        record("OAuth2Proxy=none", "none"),
        vec![RecordedProxyPolicy::None],
        "OAuth2Proxy=none is direct"
    );

    drop(sidecar);
}

#[test]
fn tls_failure_under_system_trust_is_08001() {
    let _seams = begin();
    // With only the system store, a scripted discovery network failure is the
    // hermetic equivalent of a TLS handshake the system trust does not accept.
    let _transport = install_scripted_transport(
        ScriptedTransport::new().discovery(DiscoveryMode::NetworkFailure),
    );
    let sidecar = fixture("auth-record");
    let text = discovered("system-trust-failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "TLS failure under system trust",
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn proxy_connect_failure_is_08001() {
    let _seams = begin();
    // The scripted seam has no distinct proxy-failure mode; its token transport
    // error stands in for a refused CONNECT tunnel or a 407 under the explicit
    // proxy. The assertion is still an actual transport failure, not a guess.
    let _transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Timeout));
    let sidecar = fixture("auth-record");
    let text = format!(
        "{};OAuth2Proxy=http://127.0.0.1:3128",
        client_credentials("proxy-failure")
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "proxy CONNECT refused");
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_discovery_url_drives_discovery_end_to_end() {
    let _seams = begin();
    // The document's issuer differs from the discovery URL, so success proves
    // the host adopts the document issuer when no issuer was supplied rather
    // than matching it against the URL.
    let transport = install_scripted_transport(
        ScriptedTransport::new().discovery(DiscoveryMode::IssuerMismatch),
    );
    let sidecar = fixture("auth-both");
    let discovery_url = "https://discovery-sidecar.invalid/oidc-config";
    discovery_provider(&sidecar, discovery_url);

    // No explicit endpoint or issuer: only the sidecar's discovery URL can
    // resolve the token endpoint.
    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=sidecar-discovery-client;\
         OAuth2ClientSecret=sidecar-discovery-secret;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.discovery_requests();
    assert_eq!(
        requests.len(),
        1,
        "one discovery GET expected: {requests:?}"
    );
    assert_eq!(
        requests[0].url, discovery_url,
        "the host must fetch the exact sidecar discovery URL"
    );
    assert_ne!(
        requests[0].url,
        format!("{discovery_url}/.well-known/openid-configuration"),
        "the discovery URL must not be treated as an issuer"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn explicit_discovery_url_wins_over_sidecar_provider() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    let sidecar_url = "https://discovery-sidecar.invalid/oidc-config";
    discovery_provider(&sidecar, sidecar_url);

    let explicit_url = "https://discovery-explicit.invalid/oidc-config";
    let text = format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=explicit-discovery-client;\
         OAuth2ClientSecret=explicit-discovery-secret;\
         OAuth2DiscoveryUrl={explicit_url};\
         OAuth2HttpTimeoutMs=2000"
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, &text),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let requests = transport.discovery_requests();
    assert_eq!(
        requests.len(),
        1,
        "one discovery GET expected: {requests:?}"
    );
    assert_eq!(
        requests[0].url, explicit_url,
        "the explicit discovery URL must win over the sidecar provider"
    );
    assert_ne!(
        requests[0].url, sidecar_url,
        "the sidecar discovery URL must not be fetched"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn non_https_sidecar_discovery_url_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    discovery_provider(&sidecar, "http://discovery-sidecar.invalid/oidc-config");

    // Every explicit key is valid and satisfies the flow; the provider's
    // non-https discovery URL alone is the defect, validated fail-closed.
    let text = "OAuth2Preset=client_credentials;\
         OAuth2ClientId=non-https-client;\
         OAuth2ClientSecret=non-https-secret;\
         OAuth2TokenEndpoint=https://token-non-https.invalid/token;\
         OAuth2HttpTimeoutMs=2000";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "non-https sidecar discovery URL",
    );
    assert!(
        transport.requests().is_empty(),
        "a host configuration defect must fail before any request: {:?}",
        transport.requests()
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn discovery_url_issuer_mismatch_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    let issuer = "https://issuer-mismatch-test.invalid";
    let discovery_url = "https://discovery-mismatch.invalid/oidc-config";
    // The explicit discovery URL is fetched instead of the issuer's well-known
    // URL; the document derived for that URL names a different issuer.
    let text = format!(
        "OAuth2Preset=client_credentials;\
         OAuth2ClientId=mismatch-client;\
         OAuth2ClientSecret=mismatch-secret;\
         OAuth2Issuer={issuer};\
         OAuth2DiscoveryUrl={discovery_url};\
         OAuth2HttpTimeoutMs=2000"
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "discovery issuer mismatch");
    let requests = transport.discovery_requests();
    assert_eq!(
        requests.len(),
        1,
        "one discovery GET expected: {requests:?}"
    );
    assert_eq!(
        requests[0].url, discovery_url,
        "the explicit discovery URL must be fetched"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn sidecar_token_response_field_names_drive_the_connect() {
    let _seams = begin();

    // Relative seconds: the renamed expires_in is a duration, so the computed
    // expiry is in the future and the second connect reuses the cached token.
    {
        let transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::RenamedFields));
        let sidecar = fixture("auth-both");
        install_provider(&sidecar, "renamed-relative");
        renamed_field_provider(&sidecar, "relative_seconds");
        let text = client_credentials("renamed-relative");

        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(
            requests.len(),
            1,
            "one token request expected: {requests:?}"
        );
        assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(
            transport.token_requests().len(),
            1,
            "a relative expiry in the future must be reused"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // Absolute Unix seconds: the same renamed expires_in the relative case
    // reads as a 3600-second duration is now a 1970 Unix timestamp, so the
    // token is already expired and the second connect refreshes with the
    // renamed refresh token instead of reusing the cached access token.
    {
        let transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::RenamedFields));
        let sidecar = fixture("auth-both");
        install_provider(&sidecar, "renamed-absolute");
        renamed_field_provider(&sidecar, "absolute_unix_seconds");
        let text = client_credentials("renamed-absolute");

        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(
            requests.len(),
            1,
            "one token request expected: {requests:?}"
        );
        assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(
            requests.len(),
            2,
            "a past absolute expiry must not be reused: {requests:?}"
        );
        assert_eq!(
            requests[1].field("grant_type"),
            Some("refresh_token"),
            "the renamed refresh_token must drive the silent refresh"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }
}

#[test]
fn invalid_sidecar_token_response_field_map_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();

    // `error` is reserved for the OAuth error object.
    assert_invalid_field_map(&transport, "reserved", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "error");
    });

    // Two effective names must not collide.
    assert_invalid_field_map(&transport, "duplicate", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "duplicate_name");
        sidecar.set_env(TOKEN_RESPONSE_TOKEN_TYPE, "duplicate_name");
    });

    // A non-empty name is at most 128 UTF-8 bytes.
    let over_length = "x".repeat(129);
    assert_invalid_field_map(&transport, "over-length", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, &over_length);
    });

    // No C0 control character (U+0000-U+001F) and no DEL (U+007F).
    assert_invalid_field_map(&transport, "control", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "bad\u{1}name");
    });
    assert_invalid_field_map(&transport, "del", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "bad\u{7f}name");
    });

    // An expiry-mode value outside the enum is rejected.
    assert_invalid_field_map(&transport, "unknown-expiry-mode", |sidecar| {
        sidecar.set_env(TOKEN_RESPONSE_EXPIRY_MODE, "not_a_mode");
    });
}
