// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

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
    ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter, ScriptedDiscoveryClock,
    ScriptedTransport, TokenMode, clear_token_cache, install_scripted_browser,
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    install_scripted_discovery_clock, install_scripted_token_clock, install_scripted_transport,
    take_scripted_browser, take_scripted_device_code_clock, take_scripted_device_code_presenter,
    take_scripted_discovery_clock, take_scripted_token_clock, take_scripted_transport,
};
use flex_odbc::setup_engine::engine::take_scripted_dialog;
use flex_odbc::setup_engine::engine::{DialogOutcome, ScriptedDialog, install_scripted_dialog};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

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
    _env: EnvGuard,
}

impl Drop for Seams {
    fn drop(&mut self) {
        let _ = take_scripted_transport();
        let _ = take_scripted_browser();
        let _ = take_scripted_dialog();
        let _ = take_scripted_discovery_clock();
        let _ = take_scripted_token_clock();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        clear_token_cache();
        let _dir = self.cache_root.take();
        // `_env` restores the prior `OAUTH_CACHE_ROOT` value when dropped.
    }
}

fn begin() -> Seams {
    let _ = take_scripted_transport();
    let _ = take_scripted_browser();
    let _ = take_scripted_dialog();
    let _ = take_scripted_discovery_clock();
    let _ = take_scripted_token_clock();
    let _ = take_scripted_device_code_presenter();
    let _ = take_scripted_device_code_clock();
    clear_token_cache();
    let cache_root = tempfile::tempdir().expect("a throwaway cache root");
    let env = EnvGuard::new();
    env.set(OAUTH_CACHE_ROOT, cache_root.path());
    Seams {
        cache_root: Some(cache_root),
        _env: env,
    }
}

/// A throwaway cache root whose files a persistence test inspects.
struct CacheRoot {
    dir: tempfile::TempDir,
    _env: EnvGuard,
}

impl CacheRoot {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("cache root");
        let env = EnvGuard::new();
        env.set(OAUTH_CACHE_ROOT, dir.path());
        Self { dir, _env: env }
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

/// The sidecar provider for the client-credentials flow, with a unique cache
/// partition. The connection string carries only the host-side secret.
fn install_client_credentials_provider(sidecar: &SidecarConfig, unique: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{unique}.invalid/token"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
}

/// A host-side client secret selecting the OAuth2 family; the sidecar provider
/// supplies every provider setting.
fn client_credentials(unique: &str) -> String {
    format!("OAuth2ClientSecret=client-secret-{unique}")
}

/// The sidecar provider for the authorization-code flow with a unique cache
/// partition.
fn install_authorization_code_provider(sidecar: &SidecarConfig, unique: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "authorization_code");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT",
        &format!("https://authorize-{unique}.invalid/authorize"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{unique}.invalid/token"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "2000");
}

/// A host-side client secret selecting the OAuth2 family for the
/// authorization-code flow.
fn authorization_code(unique: &str) -> String {
    format!("OAuth2ClientSecret=client-secret-{unique}")
}

/// The sidecar provider for a client-credentials flow whose endpoints come
/// from discovery: a unique issuer and no explicit token endpoint.
fn install_discovered_provider(sidecar: &SidecarConfig, unique: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("discovered-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_ISSUER",
        &format!("https://issuer-{unique}.invalid"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
}

/// A host-side client secret selecting the OAuth2 family for the discovered
/// client-credentials flow.
fn discovered(unique: &str) -> String {
    format!("OAuth2ClientSecret=discovered-secret-{unique}")
}

fn install_provider(sidecar: &SidecarConfig, suffix: &str) {
    install_provider_flow(sidecar, suffix, "authorization_code");
}

fn install_provider_flow(sidecar: &SidecarConfig, suffix: &str, flow: &str) {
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
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        "sidecar-discovery-client",
    );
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

/// A literal pre-acquired token with a valid host-side secret: only the
/// sidecar's token-response map can fail this connect.
fn literal_token_with_valid_config(unique: &str) -> String {
    format!(
        "OAuth2AccessToken=literal-{unique};\
         OAuth2ClientSecret=invalid-map-secret-{unique}"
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

    // NOPROMPT with an authorization-code provider.
    {
        let sidecar = fixture("auth-both");
        install_authorization_code_provider(&sidecar, "a-noprompt");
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
    install_authorization_code_provider(&sidecar, "mode");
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
    install_client_credentials_provider(&sidecar, "a-cached");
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
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "refresh-client");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        "https://refresh.invalid/token",
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    let text = "OAuth2RefreshToken=seed-refresh-token";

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
    install_client_credentials_provider(&sidecar, "a-cc");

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
    install_provider(&sidecar, "pre-acquired");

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
fn sidecar_provider_config_is_authoritative() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider_flow(&sidecar, "authoritative", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "post");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "1234");

    // The connection string carries only the host-side secret; every provider
    // setting comes from the sidecar.
    let text = "OAuth2ClientSecret=authoritative-secret";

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
    assert_eq!(
        requests[0].url, "https://token-authoritative.invalid/token",
        "the provider token endpoint must be used"
    );
    assert_eq!(
        requests[0].field("client_id"),
        Some("sidecar-client-authoritative")
    );
    assert_eq!(
        requests[0].field("scope"),
        Some("sidecar-scope-authoritative")
    );
    assert!(
        requests[0].has_field("client_secret"),
        "client_auth=post puts the host-side secret in the form"
    );
    assert!(!requests[0].has_basic_authorization);
    assert_eq!(
        requests[0].timeout,
        Duration::from_millis(1234),
        "the provider http_timeout_ms bounds the request"
    );
    let report = sidecar.reported();
    assert!(
        report
            .lines()
            .any(|line| line == "oauth2 scope=sidecar-scope-authoritative"),
        "{report}"
    );
    assert!(
        report
            .lines()
            .any(|line| line == "oauth2 issuer=https://issuer-authoritative.invalid"),
        "{report}"
    );
    free_pair(env, dbc);
    drop(sidecar);
}

#[test]
fn client_secret_refresh_token_and_code_verifier_never_come_from_the_sidecar() {
    let _seams = begin();
    let _browser = browser();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider_flow(&sidecar, "nosecret", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "explicit-client");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        "https://explicit.invalid/token",
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");

    let text = "OAuth2ClientSecret=explicit-client-secret";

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
    install_provider(&sidecar, "rejected");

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
    install_provider(&sidecar, "one-token");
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
    install_client_credentials_provider(&sidecar, "a-late");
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
    install_authorization_code_provider(&sidecar, "a-interactive");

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
    install_authorization_code_provider(&sidecar, "a-timeout");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "200");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = authorization_code("a-timeout");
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
    install_authorization_code_provider(&sidecar, "a-denied");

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
    install_client_credentials_provider(&sidecar, "a-nonbearer");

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
    install_client_credentials_provider(&sidecar, "a-malformed");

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
    install_provider(&sidecar, "sentinel");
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
    install_discovered_provider(&sidecar, "ttl");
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
    install_discovered_provider(&sidecar, "expired");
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
    install_discovered_provider(&sidecar, "token-failure");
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

const WAIT: Duration = Duration::from_secs(10);
const REPORT_WAIT: Duration = Duration::from_secs(60);

/// The sidecar provider for the mid-session refresh tests, with a unique cache
/// partition.
fn install_refresh_provider(sidecar: &SidecarConfig, unique: &str) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("refresh-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{unique}.invalid/token"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
}

/// The sidecar provider for a stalled mid-session refresh with the given HTTP
/// deadline.
fn install_stalled_refresh_provider(sidecar: &SidecarConfig, unique: &str, timeout_ms: u64) {
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("stalled-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        &format!("https://token-{unique}.invalid/token"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    let timeout = timeout_ms.to_string();
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", &timeout);
}

/// A host-side refresh token with no pre-acquired access token, so `connect`
/// runs the `refresh_token` grant.
fn refresh_connection(unique: &str) -> String {
    format!("OAuth2RefreshToken=seed-refresh-{unique}")
}

/// A pre-acquired access token plus a refresh token for the mid-session path.
fn access_and_refresh_connection(_unique: &str, access: &str, refresh: &str) -> String {
    format!("OAuth2AccessToken={access};OAuth2RefreshToken={refresh}")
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
    let deadline = Instant::now() + REPORT_WAIT;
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
    install_refresh_provider(&sidecar, "refresh-retry");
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
    install_provider(&sidecar, "no-refresh-gate");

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
    install_refresh_provider(&sidecar, "refresh-twice");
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
    install_refresh_provider(&sidecar, "refresh-reject");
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
    install_refresh_provider(&sidecar, "refresh-malformed");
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
    install_refresh_provider(&sidecar, "refresh-hang");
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
    install_refresh_provider(&sidecar, "refresh-sentinel");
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
    install_refresh_provider(&sidecar, "refresh-cancel");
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
fn stalled_refresh_connection(unique: &str, _timeout_ms: u64) -> String {
    format!(
        "OAuth2AccessToken=stalled-access-{unique};\
         OAuth2RefreshToken=stalled-refresh-{unique}"
    )
}

#[test]
fn cancel_during_stalled_token_exchange_is_hy008_and_sends_no_refresh() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-refresh");
    install_stalled_refresh_provider(&sidecar, "stalled-cancel", 5000);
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
    let sidecar = fixture("auth-both");
    install_client_credentials_provider(&sidecar, "connect-stalled-cancel");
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
        1,
        "the provider exchange precedes the token request: {report}"
    );

    free_pair(env, dbc);
    drop(sidecar);
}

/// A device-code connect whose token poll stalls is the same host-side
/// acquisition cancel: `HY008` on the DBC and no discovery re-fetch, even
/// though the token endpoint came from discovery (ARC007).
#[test]
fn connect_cancel_during_a_stalled_device_poll_is_hy008_without_a_refetch() {
    let _seams = begin();
    let _browser = browser();
    let _presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
    let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-record");
    let unique = "device-stalled-cancel";
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "device_code");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        &format!("client-{unique}"),
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        &format!("https://device-{unique}.invalid/device"),
    );
    sidecar.set_env(
        SIDECAR_DISCOVERY_URL,
        &format!("https://issuer-{unique}.invalid/oidc-config"),
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", &format!("scope-{unique}"));
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "5000");
    let text = "DSN=mock;".to_owned();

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

/// Generous ceiling for the configured 400 ms token-exchange deadline: the
/// 28000 SQLSTATE and the 300 ms floor prove the deadline fired.
const STALLED_EXCHANGE_BOUND: Duration = Duration::from_secs(4);

#[test]
fn stalled_token_exchange_is_28000_after_one_deadline() {
    let _seams = begin();
    let transport = install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
    let sidecar = fixture("auth-refresh");
    install_stalled_refresh_provider(&sidecar, "stalled-deadline", 400);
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
        elapsed >= Duration::from_millis(300) && elapsed < STALLED_EXCHANGE_BOUND,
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
    install_refresh_provider(&sidecar, "refresh-closed");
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
    install_authorization_code_provider(&sidecar, "persisted-reuse");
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
    install_authorization_code_provider(&sidecar, "persisted-expired");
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
    install_authorization_code_provider(&sidecar, "persisted-reactive");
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
    install_authorization_code_provider(&sidecar, "persisted-invalid-grant");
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
    install_authorization_code_provider(&sidecar, "persisted-unusable-root");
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
fn seams_drop_restores_prior_oauth_cache_root() {
    let sentinel = "q10-sentinel-seams";
    let env = EnvGuard::new();
    env.set(OAUTH_CACHE_ROOT, sentinel);
    let seams = begin();
    assert_ne!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok(sentinel),
        "begin() must point the cache root at a throwaway directory"
    );
    drop(seams);
    assert_eq!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok(sentinel),
        "Seams::drop must restore the prior cache root"
    );
}

#[test]
fn cache_root_drop_restores_prior_oauth_cache_root() {
    let sentinel = "q10-sentinel-cache-root";
    let env = EnvGuard::new();
    env.set(OAUTH_CACHE_ROOT, sentinel);
    let root = CacheRoot::new();
    assert_ne!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok(sentinel),
        "CacheRoot::new must point the cache root at a throwaway directory"
    );
    drop(root);
    assert_eq!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok(sentinel),
        "CacheRoot::drop must restore the prior cache root"
    );
}

#[test]
fn seams_drop_restores_prior_oauth_cache_root_after_direct_set() {
    let sentinel = "q10-sentinel-direct";
    let env = EnvGuard::new();
    env.set(OAUTH_CACHE_ROOT, sentinel);
    let seams = begin();
    // Mirrors `unusable_cache_root_does_not_fail_connect`: a direct override
    // after `begin()`.
    // SAFETY: the suite runs with `--test-threads=1`.
    unsafe { std::env::set_var(OAUTH_CACHE_ROOT, "q10-direct-override") };
    assert_eq!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok("q10-direct-override"),
        "the direct override must apply"
    );
    drop(seams);
    assert_eq!(
        std::env::var(OAUTH_CACHE_ROOT).as_deref(),
        Ok(sentinel),
        "Seams::drop must restore the prior cache root after a direct override"
    );
}

#[test]
fn persisted_sentinel_token_is_absent_from_the_file_and_diagnostics() {
    let _seams = begin();
    let _browser = browser();
    let _transport =
        install_scripted_transport(ScriptedTransport::new().token(TokenMode::RotatedRefresh));
    let sidecar = fixture("auth-record");
    install_authorization_code_provider(&sidecar, "persisted-sentinel");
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

/// Connect with a literal pre-acquired access token under a fresh environment
/// whose sidecar provider carries `redirect_uri` (empty means absent).
fn preacquired_connect_with_provider(
    sidecar: &SidecarConfig,
    redirect_uri: Option<&str>,
) -> (SQLRETURN, String) {
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI",
        redirect_uri.unwrap_or(""),
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let result = connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=pre-acquired");
    let report = diagnostics(SQL_HANDLE_DBC, dbc);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    (result, report)
}

#[test]
fn custom_scheme_redirect_is_im001_for_authorization_code() {
    let _seams = begin();
    let browser = browser();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    install_provider(&sidecar, "redirect");
    for redirect_uri in ["myapp:/callback", "myapp://callback"] {
        // With a pre-acquired token and NOPROMPT the interactive consent path
        // is skipped, so config validation alone must reject the custom scheme.
        let (result, report) = preacquired_connect_with_provider(&sidecar, Some(redirect_uri));
        assert_eq!(result, SQL_ERROR, "{redirect_uri}: {report}");
        assert!(report.starts_with("IM001:"), "{redirect_uri}: {report}");

        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI", redirect_uri);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let text = authorization_code("a-custom-scheme");
        assert_eq!(connect(dbc, SQL_DRIVER_COMPLETE, &text), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "a custom-scheme redirect");
        assert!(
            browser.launched().is_empty(),
            "the redirect is validated before any browser launch"
        );
        assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
    for redirect_uri in [
        None,
        Some("http://127.0.0.1:1234/callback"),
        Some("http://localhost/callback"),
        Some("http://[::1]:1234/callback"),
    ] {
        let (result, report) = preacquired_connect_with_provider(&sidecar, redirect_uri);
        assert_eq!(result, SQL_SUCCESS, "{redirect_uri:?}: {report}");
    }
    drop(sidecar);
}

#[test]
fn loopback_default_and_grammar_are_unchanged() {
    let _seams = begin();
    let _transport = transport();
    let sidecar = fixture("auth-record");
    install_provider(&sidecar, "loopback");
    for redirect_uri in [
        None,
        Some("http://127.0.0.1:1234/callback"),
        Some("http://localhost/callback"),
        Some("http://[::1]:1234/callback"),
    ] {
        let (result, report) = preacquired_connect_with_provider(&sidecar, redirect_uri);
        assert_eq!(result, SQL_SUCCESS, "{redirect_uri:?}: {report}");
    }
    for redirect_uri in ["https://127.0.0.1/callback", "http://example.com/callback"] {
        let (result, report) = preacquired_connect_with_provider(&sidecar, Some(redirect_uri));
        assert_eq!(result, SQL_ERROR, "{redirect_uri}: {report}");
        assert!(report.starts_with("IM001:"), "{redirect_uri}: {report}");
    }
    drop(sidecar);
}

#[test]
fn redirect_uri_is_ignored_for_client_credentials_and_device_code() {
    let _seams = begin();
    let browser = browser();
    let transport = transport();
    let presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
    let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
    let sidecar = fixture("auth-record");

    // Client credentials: the non-loopback redirect is ignored, not validated.
    install_client_credentials_provider(&sidecar, "a-cc-redirect");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI",
        "http://example.com/callback",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = client_credentials("a-cc-redirect");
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

    // Device code: the non-loopback redirect is ignored, not validated.
    sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "device_code");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID",
        "client-a-device-redirect",
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT",
        "https://device-a-device-redirect.invalid/device",
    );
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
        "https://token-a-device-redirect.invalid/token",
    );
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", "scope-a-device-redirect");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");
    sidecar.set_env(
        "MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI",
        "http://example.com/callback",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let text = "DSN=mock;";
    assert_eq!(
        connect(dbc, SQL_DRIVER_COMPLETE, text),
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

// --- Enterprise HTTP policy (system trust and proxy) ---

#[test]
fn system_trust_policy_reaches_the_transport() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-record");
    install_discovered_provider(&sidecar, "system-trust");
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
    install_discovered_provider(&sidecar, "proxy-explicit");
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
    install_provider(&sidecar, "https-proxy");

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
        install_client_credentials_provider(&sidecar, &format!("proxy-{unique}"));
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
    install_discovered_provider(&sidecar, "system-trust-failure");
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
    install_client_credentials_provider(&sidecar, "proxy-failure");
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

    // No provider endpoint or issuer: only the sidecar's discovery URL can
    // resolve the token endpoint.
    let text = "OAuth2ClientSecret=sidecar-discovery-secret";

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
fn sidecar_owned_discovery_url_key_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    discovery_provider(&sidecar, "https://discovery-sidecar.invalid/oidc-config");

    let text = "OAuth2ClientSecret=explicit-discovery-secret;\
         OAuth2DiscoveryUrl=https://discovery-explicit.invalid/oidc-config";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, text), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "IM001",
        "sidecar-owned OAuth2DiscoveryUrl key",
    );
    assert!(
        transport.requests().is_empty(),
        "a sidecar-owned key must fail before any request: {:?}",
        transport.requests()
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request auth_config"),
        0,
        "the key is rejected before auth_config: {report}"
    );
    assert_eq!(
        count(&report, "request connect"),
        0,
        "the key is rejected before connect: {report}"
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

    // The host-side secret is valid; the provider's non-https discovery URL
    // alone is the defect, validated fail-closed.
    let text = "OAuth2ClientSecret=non-https-secret";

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
    // The provider discovery URL is fetched instead of the issuer's well-known
    // URL; the document derived for that URL names a different issuer.
    discovery_provider(&sidecar, discovery_url);
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_ISSUER", issuer);
    let text = "OAuth2ClientSecret=mismatch-secret";

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, text), SQL_ERROR);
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
        install_provider_flow(&sidecar, "renamed-relative", "client_credentials");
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
        install_provider_flow(&sidecar, "renamed-absolute", "client_credentials");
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

#[test]
fn sidecar_owned_oauth2_keys_are_rejected_before_auth_config() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    install_provider(&sidecar, "owned-keys");

    let keys = [
        ("OAuth2Preset", "client_credentials"),
        ("OAuth2Flow", "client_credentials"),
        ("OAuth2ClientId", "explicit-client"),
        ("OAuth2ClientAuth", "post"),
        ("OAuth2DiscoveryUrl", "https://explicit.invalid/oidc-config"),
        ("OAuth2Issuer", "https://explicit.invalid"),
        (
            "OAuth2AuthorizationEndpoint",
            "https://explicit.invalid/authorize",
        ),
        ("OAuth2TokenEndpoint", "https://explicit.invalid/token"),
        (
            "OAuth2DeviceAuthorizationEndpoint",
            "https://explicit.invalid/device",
        ),
        ("OAuth2Scope", "explicit-scope"),
        ("OAuth2RedirectUri", "http://127.0.0.1:1234/callback"),
        ("OAuth2HttpTimeoutMs", "1234"),
        ("OAuth2InteractiveTimeoutMs", "1234"),
    ];
    for (key, value) in keys {
        let text = format!("OAuth2ClientSecret=owned-secret;{key}={value}");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, &text), SQL_ERROR, "{key}");
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        assert!(diagnostic.starts_with("IM001:"), "{key}: {diagnostic}");
        assert!(diagnostic.contains(key), "{key}: {diagnostic}");
        assert!(
            diagnostic.contains("sidecar owns OAuth2 provider configuration"),
            "{key}: {diagnostic}"
        );
        assert!(
            !diagnostic.contains(value),
            "{key}: the value must not be echoed: {diagnostic}"
        );
        free_pair(env, dbc);
    }
    assert!(
        transport.requests().is_empty(),
        "a sidecar-owned key must fail before any request: {:?}",
        transport.requests()
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request auth_config"),
        0,
        "the key is rejected before auth_config: {report}"
    );
    assert_eq!(
        count(&report, "request connect"),
        0,
        "the key is rejected before connect: {report}"
    );
    drop(sidecar);
}

#[test]
fn material_only_sidecar_oauth2_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-material-only");
    for text in [
        "OAuth2AccessToken=literal-token",
        "OAuth2ClientSecret=client-secret",
    ] {
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect(dbc, SQL_DRIVER_NOPROMPT, text), SQL_ERROR, "{text}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "material-only sidecar OAuth2");
        free_pair(env, dbc);
    }
    assert!(
        transport.requests().is_empty(),
        "a material-only sidecar must fail before any request: {:?}",
        transport.requests()
    );
    let report = sidecar.reported();
    assert_eq!(
        count(&report, "request auth_config"),
        0,
        "no auth_config is sent without config support: {report}"
    );
    assert_eq!(
        count(&report, "request connect"),
        0,
        "no connect is sent for the rejected OAuth2 family: {report}"
    );
    drop(sidecar);
}

#[test]
fn empty_methods_or_absent_provider_oauth2_is_im001_end_to_end() {
    let _seams = begin();
    let transport = transport();

    // Empty methods list and no provider.
    let sidecar = fixture("auth-config-empty");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=literal"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "empty methods");
    free_pair(env, dbc);
    drop(sidecar);

    // Non-empty methods but no OAuth2Provider message.
    let sidecar = fixture("auth-both");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=literal"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "absent provider");
    free_pair(env, dbc);
    drop(sidecar);

    assert!(
        transport.requests().is_empty(),
        "no network request is made: {:?}",
        transport.requests()
    );
}

#[test]
fn provider_validation_failures_are_im001_end_to_end() {
    type Configure = fn(&SidecarConfig);

    let _seams = begin();
    let transport = transport();
    let cases: [(&str, Configure); 10] = [
        ("unknown default_flow", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "not_a_flow");
        }),
        ("unknown client_auth", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "not_a_mode");
        }),
        ("default flow not in flows", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOWS", "client_credentials");
        }),
        ("unknown flows entry", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_FLOWS",
                "authorization_code,not_a_flow",
            );
        }),
        ("non-https token endpoint", |sidecar| {
            sidecar.set_env(
                "MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT",
                "http://token.invalid/token",
            );
        }),
        ("non-https discovery_url", |sidecar| {
            sidecar.set_env(
                SIDECAR_DISCOVERY_URL,
                "http://discovery.invalid/oidc-config",
            );
        }),
        ("invalid redirect_uri", |sidecar| {
            sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI", "myapp:/callback");
        }),
        ("reserved cross-name token_response_fields", |sidecar| {
            sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "refresh_token");
        }),
        ("access_token mapped to id_token", |sidecar| {
            sidecar.set_env(TOKEN_RESPONSE_ACCESS_TOKEN, "id_token");
        }),
        ("refresh_token mapped to id_token", |sidecar| {
            sidecar.set_env(TOKEN_RESPONSE_REFRESH_TOKEN, "id_token");
        }),
    ];
    for (index, (name, configure)) in cases.into_iter().enumerate() {
        let sidecar = fixture("auth-both");
        install_provider(&sidecar, &format!("validation-{index}"));
        configure(&sidecar);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2AccessToken=literal"),
            SQL_ERROR,
            "{name}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", name);
        free_pair(env, dbc);
        drop(sidecar);
    }
    assert!(
        transport.requests().is_empty(),
        "provider validation fails before any request: {:?}",
        transport.requests()
    );
}

#[test]
fn provider_values_take_effect_end_to_end() {
    let _seams = begin();

    // default_flow selects authorization_code, with the default ephemeral
    // loopback redirect.
    {
        let browser = browser();
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_provider(&sidecar, "flow-authz");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_COMPLETE, &authorization_code("flow-authz")),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(browser.launched().len(), 1);
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("authorization_code"));
        let redirect = requests[0].field("redirect_uri").expect("redirect uri");
        assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
        assert!(redirect.ends_with("/callback"), "{redirect}");
        free_pair(env, dbc);
        drop(sidecar);
    }

    // default_flow selects client_credentials; client_auth=basic uses Basic.
    {
        let _browser = browser();
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "flow-cc-basic", "client_credentials");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "basic");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_NOPROMPT,
                &client_credentials("flow-cc-basic")
            ),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("client_credentials"));
        assert!(requests[0].has_basic_authorization);
        free_pair(env, dbc);
        drop(sidecar);
    }

    // client_auth=post puts the host-side secret in the form.
    {
        let _browser = browser();
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "flow-cc-post", "client_credentials");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH", "post");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_NOPROMPT,
                &client_credentials("flow-cc-post")
            ),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0].has_field("client_secret"),
            "client_auth=post puts the host-side secret in the form"
        );
        assert!(!requests[0].has_basic_authorization);
        free_pair(env, dbc);
        drop(sidecar);
    }

    // default_flow selects device_code.
    {
        let _browser = browser();
        let transport = transport();
        let presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
        let _clock = install_scripted_device_code_clock(ScriptedDeviceCodeClock::new());
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "flow-device", "device_code");
        sidecar.set_env("MOCK_SIDECAR_AUTH_REQUIRED", "oauth2");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_COMPLETE, "DSN=mock;"),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(presenter.presented().len(), 1);
        let requests = transport.token_requests();
        assert!(
            requests.iter().any(|request| request.field("grant_type")
                == Some("urn:ietf:params:oauth:grant-type:device_code")),
            "the device grant must run: {requests:?}"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // A fixed-port provider redirect_uri is bound and carried into the token
    // exchange.
    {
        let browser = browser();
        let transport = transport();
        let reserved = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let port = reserved.local_addr().expect("reserved address").port();
        drop(reserved);
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");
        let sidecar = fixture("auth-record");
        install_provider(&sidecar, "flow-fixed-port");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI", &redirect_uri);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_COMPLETE,
                &authorization_code("flow-fixed-port")
            ),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let records = browser.launched();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].redirect_uri, redirect_uri);
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].field("redirect_uri"),
            Some(redirect_uri.as_str())
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // http_timeout_ms bounds the token exchange.
    {
        let _browser = browser();
        let _transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "flow-http-timeout", "client_credentials");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "200");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let started = Instant::now();
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_NOPROMPT,
                &client_credentials("flow-http-timeout")
            ),
            SQL_ERROR
        );
        let elapsed = started.elapsed();
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "http_timeout_ms bound");
        assert!(
            elapsed >= Duration::from_millis(150) && elapsed < WAIT,
            "the provider http_timeout_ms bounds the exchange, took {elapsed:?}"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // interactive_timeout_ms bounds the consent wait.
    {
        let _browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = transport();
        let sidecar = fixture("auth-record");
        install_provider(&sidecar, "flow-interactive-timeout");
        sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS", "200");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let started = Instant::now();
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_COMPLETE,
                &authorization_code("flow-interactive-timeout")
            ),
            SQL_ERROR
        );
        let elapsed = started.elapsed();
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY008", "interactive_timeout_ms bound");
        assert!(
            elapsed >= Duration::from_millis(150) && elapsed < WAIT,
            "the provider interactive_timeout_ms bounds the consent wait, took {elapsed:?}"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }
}

#[test]
fn provider_scope_and_issuer_are_carried_into_oauth2_auth() {
    let _seams = begin();
    let _browser = browser();
    let _transport = transport();

    // No response scope: the provider default_scope and issuer are carried.
    {
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "scope-default", "client_credentials");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_NOPROMPT,
                &client_credentials("scope-default")
            ),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert!(
            report
                .lines()
                .any(|line| line == "oauth2 scope=sidecar-scope-scope-default"),
            "{report}"
        );
        assert!(
            report
                .lines()
                .any(|line| line == "oauth2 issuer=https://issuer-scope-default.invalid"),
            "{report}"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // A response scope overrides the provider default_scope.
    {
        let _transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::RenamedFields));
        let sidecar = fixture("auth-record");
        install_provider_flow(&sidecar, "scope-response", "client_credentials");
        renamed_field_provider(&sidecar, "relative_seconds");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(
                dbc,
                SQL_DRIVER_NOPROMPT,
                &client_credentials("scope-response")
            ),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let report = sidecar.reported();
        assert!(
            report.lines().any(|line| line == "oauth2 scope=read"),
            "the response scope must be carried: {report}"
        );
        assert!(
            report
                .lines()
                .any(|line| line == "oauth2 issuer=https://issuer-scope-response.invalid"),
            "{report}"
        );
        free_pair(env, dbc);
        drop(sidecar);
    }
}

#[test]
fn host_side_oauth2_keys_still_work_end_to_end() {
    let _seams = begin();
    let _browser = browser();

    // OAuth2ClientSecret selects OAuth2 and stays redacted.
    {
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_client_credentials_provider(&sidecar, "host-secret");
        let sentinel = "HOST-SECRET-sentinel-9a1";
        let text = format!("OAuth2ClientSecret={sentinel}");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        assert_eq!(transport.token_requests().len(), 1);
        free_pair(env, dbc);
        drop(sidecar);
    }

    // A literal access token connects without any network request.
    {
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_client_credentials_provider(&sidecar, "host-access");
        let sentinel = "HOST-ACCESS-sentinel-9a2";
        let text = format!("OAuth2AccessToken={sentinel}");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        assert!(
            transport.requests().is_empty(),
            "a literal access token makes no request: {:?}",
            transport.requests()
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // A literal refresh token runs the refresh grant and stays redacted.
    {
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_client_credentials_provider(&sidecar, "host-refresh");
        let sentinel = "HOST-REFRESH-sentinel-9a3";
        let text = format!("OAuth2RefreshToken={sentinel}");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let diagnostic = diagnostics(SQL_HANDLE_DBC, dbc);
        let report = sidecar.reported();
        assert!(!diagnostic.contains(sentinel), "{diagnostic}");
        assert!(!report.contains(sentinel), "{report}");
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].field("grant_type"), Some("refresh_token"));
        free_pair(env, dbc);
        drop(sidecar);
    }

    // OAuth2Proxy selects the explicit proxy policy.
    {
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_client_credentials_provider(&sidecar, "host-proxy");
        let text = format!(
            "{};OAuth2Proxy=http://127.0.0.1:3128",
            client_credentials("host-proxy")
        );
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let requests = transport.token_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].policy.proxy,
            RecordedProxyPolicy::Explicit {
                host: "127.0.0.1".to_owned(),
                port: 3128,
            }
        );
        free_pair(env, dbc);
        drop(sidecar);
    }

    // UID remains a host-side key and partitions the cache.
    {
        let transport = transport();
        let sidecar = fixture("auth-record");
        install_client_credentials_provider(&sidecar, "host-uid");
        let text = format!("{};UID=alice", client_credentials("host-uid"));
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect(dbc, SQL_DRIVER_NOPROMPT, &text),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(transport.token_requests().len(), 1);
        free_pair(env, dbc);
        drop(sidecar);
    }
}

#[test]
fn sidecar_discovery_url_wins_over_sidecar_issuer() {
    let _seams = begin();
    let transport = transport();
    let sidecar = fixture("auth-both");
    let discovery_url = "https://discovery-wins.invalid/oidc-config";
    // The scripted document's issuer is derived from the discovery URL; the
    // provider issuer matches it so the connect succeeds and the fetched URL
    // proves the discovery URL won over the issuer-derived well-known URL.
    let issuer = discovery_url;
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_FLOW", "client_credentials");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID", "client-wins");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_ISSUER", issuer);
    sidecar.set_env(SIDECAR_DISCOVERY_URL, discovery_url);
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE", "scope-wins");
    sidecar.set_env("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS", "2000");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect(dbc, SQL_DRIVER_NOPROMPT, "OAuth2ClientSecret=wins-secret"),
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
        "the provider discovery URL must be fetched"
    );
    assert_ne!(
        requests[0].url,
        format!("{issuer}/.well-known/openid-configuration"),
        "the provider issuer must be ignored"
    );
    free_pair(env, dbc);
    drop(sidecar);
}
