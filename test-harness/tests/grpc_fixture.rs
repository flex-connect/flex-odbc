// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! The gRPC mock mode and the gRPC driver-config fixture (Phase 7, slice 4).

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc_test_harness::*;
use flex_odbc_test_support::{DriverConfigFixture, EnvGuard, GrpcCommandServer};

const LISTEN_WAIT: Duration = Duration::from_secs(10);

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn mock_command() -> String {
    format!("\"{}\"", mock().display())
}

/// A mock started once with its TLS flags, minted material, and its stderr.
struct MockGrpc {
    child: Child,
    addr: SocketAddr,
    // Kept last so the material files outlive the child.
    _dir: tempfile::TempDir,
    _roots: TrustRootsGuard,
    token: PathBuf,
    lines: Arc<Mutex<Vec<String>>>,
}

impl MockGrpc {
    fn start() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let rcgen::CertifiedKey { cert, signing_key } = rcgen::generate_simple_self_signed(vec![
            "localhost".to_owned(),
            "127.0.0.1".to_owned(),
        ])
        .expect("mint the test certificate");
        let pem = cert.pem();
        let ca = dir.path().join("server.pem");
        let key = dir.path().join("server-key.pem");
        let token = dir.path().join("token");
        std::fs::write(&ca, &pem).expect("write certificate");
        std::fs::write(&key, signing_key.serialize_pem()).expect("write key");
        std::fs::write(&token, "fixture-token\n").expect("write token");
        // The linked driver reads this process-global seam instead of a
        // `TransportTlsCa` key.
        let roots = TrustRootsGuard::install(pem.as_bytes()).expect("install the test trust roots");

        let mut child = Command::new(mock())
            .args([
                "--tls-cert",
                ca.to_str().expect("cert path"),
                "--tls-key",
                key.to_str().expect("key path"),
                "--bind",
                "127.0.0.1:0",
                "--token-file",
                token.to_str().expect("token path"),
                "--exit-on-free-env",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn the gRPC mock");

        let stderr = child.stderr.take().expect("piped stderr");
        let lines = Arc::new(Mutex::new(Vec::new()));
        let thread_lines = Arc::clone(&lines);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let listening = line.contains("grpc listening on ");
                thread_lines
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(line.clone());
                if listening {
                    drop(sender.send(line));
                }
            }
        });
        let line = receiver
            .recv_timeout(LISTEN_WAIT)
            .expect("the mock printed no listening line");
        let addr = line
            .split_once("grpc listening on ")
            .and_then(|(_, addr)| addr.trim().parse().ok())
            .expect("the listening line names an address");
        Self {
            child,
            addr,
            _dir: dir,
            _roots: roots,
            token,
            lines,
        }
    }

    fn config(&self) -> DriverConfigFixture {
        let config = DriverConfigFixture::new();
        config.set("ProtocolType", "protobuf");
        config.set(
            "TransportEndpoint",
            &format!("https://127.0.0.1:{}", self.addr.port()),
        );
        config.set("TransportTlsServerName", "localhost");
        config.set("TransportTokenFile", &self.token.display().to_string());
        config
    }

    fn listening_lines(&self) -> usize {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .filter(|line| line.contains("grpc listening on "))
            .count()
    }
}

impl Drop for MockGrpc {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// The report and pid files a direct mock writes.
struct Files {
    report: PathBuf,
    pidfile: PathBuf,
}

impl LifecycleConfig for Files {
    fn read_pid(&self) -> u32 {
        std::fs::read_to_string(&self.pidfile)
            .expect("sidecar pid file")
            .trim()
            .parse()
            .expect("pid")
    }

    fn reported(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }
}

#[test]
fn mock_serves_the_lifecycle_with_report_and_pid() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let pidfile = temp.path().join("pid.txt");
    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_REPORT", &report);
    env.set("MOCK_SIDECAR_PIDFILE", &pidfile);
    env.remove("MOCK_SIDECAR_MODE");

    let mock = MockGrpc::start();
    let _config = mock.config();
    let files = Files { report, pidfile };
    run_ok_path(
        &LibraryDriver::default(),
        &files,
        Expectations {
            report: true,
            pidfile: true,
            mock: true,
        },
    );

    let reported = files.reported();
    let line = "DSN=mock;UID=user;";
    assert!(
        reported.lines().filter(|value| *value == line).count() >= 2,
        "the report should show both wire connection strings: {reported:?}"
    );
    assert!(
        !reported.contains("PWD="),
        "the structured Basic wire string must omit PWD: {reported:?}"
    );
}

#[test]
fn mock_prints_one_listening_line_before_serving() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_REPORT", &report);
    env.remove("MOCK_SIDECAR_MODE");

    let mock = MockGrpc::start();
    // The line is already read; nothing has been served yet.
    assert_eq!(mock.listening_lines(), 1, "exactly one listening line");
    assert!(
        !report.exists()
            || std::fs::read_to_string(&report)
                .unwrap_or_default()
                .is_empty(),
        "the listening line must precede the first served request"
    );

    let _config = mock.config();
    let environment = alloc_env();
    expect_success(
        free_handle(SQL_HANDLE_ENV, environment),
        "free env after one request",
    );
    let reported = std::fs::read_to_string(&report).unwrap_or_default();
    assert!(
        reported.contains("request "),
        "the mock should have served a request after the line: {reported:?}"
    );
    assert_eq!(
        mock.listening_lines(),
        1,
        "still exactly one listening line"
    );
}

#[test]
fn mock_requires_a_token_or_client_ca() {
    let temp = tempfile::tempdir().expect("tempdir");
    let ca = temp.path().join("server.pem");
    let key = temp.path().join("server-key.pem");
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint the test certificate");
    std::fs::write(&ca, cert.pem()).expect("write certificate");
    std::fs::write(&key, signing_key.serialize_pem()).expect("write key");
    let ca = ca.to_str().expect("cert path");
    let key = key.to_str().expect("key path");

    let missing_credential = Command::new(mock())
        .args(["--tls-cert", ca, "--tls-key", key])
        .output()
        .expect("run the mock");
    assert!(
        !missing_credential.status.success(),
        "a credential is required"
    );
    let stderr = String::from_utf8_lossy(&missing_credential.stderr);
    assert!(stderr.contains("--token-file"), "stderr: {stderr}");
    assert!(stderr.contains("--client-ca"), "stderr: {stderr}");

    let missing_cert = Command::new(mock())
        .args(["--tls-key", key, "--token-file", "token"])
        .output()
        .expect("run the mock");
    assert!(!missing_cert.status.success(), "--tls-cert is required");
    assert!(
        String::from_utf8_lossy(&missing_cert.stderr).contains("--tls-cert"),
        "stderr: {}",
        String::from_utf8_lossy(&missing_cert.stderr)
    );

    let retired_flag = Command::new(mock())
        .args([
            "--tls-cert",
            ca,
            "--tls-key",
            key,
            "--token-file",
            "token",
            "--grpc",
        ])
        .output()
        .expect("run the mock");
    assert!(
        !retired_flag.status.success(),
        "the retired --grpc flag is rejected"
    );
    assert!(
        String::from_utf8_lossy(&retired_flag.stderr).contains("unknown argument"),
        "stderr: {}",
        String::from_utf8_lossy(&retired_flag.stderr)
    );
}

#[test]
fn mock_rejects_an_unknown_authz_deny_operation() {
    let temp = tempfile::tempdir().expect("tempdir");
    let ca = temp.path().join("server.pem");
    let key = temp.path().join("server-key.pem");
    let token = temp.path().join("token");
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint the test certificate");
    std::fs::write(&ca, cert.pem()).expect("write certificate");
    std::fs::write(&key, signing_key.serialize_pem()).expect("write key");
    std::fs::write(&token, "fixture-token\n").expect("write token");

    let output = Command::new(mock())
        .args([
            "--tls-cert",
            ca.to_str().expect("cert path"),
            "--tls-key",
            key.to_str().expect("key path"),
            "--token-file",
            token.to_str().expect("token path"),
            "--bind",
            "127.0.0.1:0",
        ])
        .env("MOCK_SIDECAR_AUTHZ_DENY", "not_a_governed_operation")
        .output()
        .expect("run the mock");
    assert_eq!(
        output.status.code(),
        Some(2),
        "an unknown deny name is a usage error: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown governed operation")
            && stderr.contains("not_a_governed_operation"),
        "stderr: {stderr}"
    );
}

#[test]
fn mock_rejects_a_bad_get_info_values_fixture_at_startup() {
    let temp = tempfile::tempdir().expect("tempdir");
    let ca = temp.path().join("server.pem");
    let key = temp.path().join("server-key.pem");
    let token = temp.path().join("token");
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint the test certificate");
    std::fs::write(&ca, cert.pem()).expect("write certificate");
    std::fs::write(&key, signing_key.serialize_pem()).expect("write key");
    std::fs::write(&token, "fixture-token\n").expect("write token");
    let ca = ca.to_str().expect("cert path");
    let key = key.to_str().expect("key path");
    let token = token.to_str().expect("token path");

    let run = |value: &str| {
        Command::new(mock())
            .args([
                "--tls-cert",
                ca,
                "--tls-key",
                key,
                "--token-file",
                token,
                "--bind",
                "127.0.0.1:0",
            ])
            .env("MOCK_SIDECAR_GET_INFO_VALUES", value)
            .output()
            .expect("run the mock")
    };

    let unknown = run("SQL_NOT_A_TYPE=1");
    assert!(
        !unknown.status.success(),
        "an unknown name is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&unknown.stderr);
    assert!(
        stderr.contains("SQL_NOT_A_TYPE") && stderr.contains("MOCK_SIDECAR_GET_INFO_VALUES"),
        "stderr: {stderr}"
    );

    let unparsable = run("SQL_GROUP_BY=not-a-number");
    assert!(
        !unparsable.status.success(),
        "an unparsable numeric payload is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&unparsable.stderr);
    assert!(
        stderr.contains("SQL_GROUP_BY") && stderr.contains("unsigned decimal"),
        "stderr: {stderr}"
    );

    let out_of_width = run("SQL_GROUP_BY=65536");
    assert!(
        !out_of_width.status.success(),
        "a payload above the InfoType width is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&out_of_width.stderr);
    assert!(
        stderr.contains("SQL_GROUP_BY") && stderr.contains("InfoType width"),
        "stderr: {stderr}"
    );

    let overflowing = run("SQL_GROUP_BY=18446744073709551616");
    assert!(
        !overflowing.status.success(),
        "a payload that overflows the integer parser is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&overflowing.stderr);
    assert!(
        stderr.contains("SQL_GROUP_BY") && stderr.contains("InfoType width"),
        "stderr: {stderr}"
    );

    let empty_payload = run("SQL_GROUP_BY=");
    assert!(
        !empty_payload.status.success(),
        "an empty payload is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&empty_payload.stderr);
    assert!(
        stderr.contains("SQL_GROUP_BY") && stderr.contains("unsigned decimal"),
        "stderr: {stderr}"
    );

    let missing_separator = run("SQL_GROUP_BY");
    assert!(
        !missing_separator.status.success(),
        "an entry without '=' is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&missing_separator.stderr);
    assert!(
        stderr.contains("SQL_GROUP_BY") && stderr.contains("<InfoTypeName>=<payload>"),
        "stderr: {stderr}"
    );

    let bogus_malformed = Command::new(mock())
        .args([
            "--tls-cert",
            ca,
            "--tls-key",
            key,
            "--token-file",
            token,
            "--bind",
            "127.0.0.1:0",
        ])
        .env("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED", "not-a-case")
        .output()
        .expect("run the mock");
    assert!(
        !bogus_malformed.status.success(),
        "an unknown malformed case is a fixture error"
    );
    let stderr = String::from_utf8_lossy(&bogus_malformed.stderr);
    assert!(
        stderr.contains("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED") && stderr.contains("not-a-case"),
        "stderr: {stderr}"
    );
}

#[test]
fn mock_honors_the_sqlstate_switches() {
    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_MODE", "fail");
    env.set("MOCK_SIDECAR_SQLSTATE", "28000");
    env.set("MOCK_SIDECAR_MESSAGE", "grpc mock rejection");
    let server = GrpcCommandServer::start(&mock_command()).expect("start the gRPC mock");
    let pem = std::fs::read(server.ca_path()).expect("read the fixture certificate");
    let _roots = TrustRootsGuard::install(&pem).expect("install the test trust roots");

    let config = DriverConfigFixture::new();
    config.set("ProtocolType", "protobuf");
    config.set("TransportEndpoint", &server.endpoint());
    config.set("TransportTlsServerName", "localhost");
    config.set(
        "TransportTokenFile",
        &server.token_path().display().to_string(),
    );

    let environment = alloc_env();
    let dbc = alloc_connect(environment);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "gRPC mock rejection");
    let text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        text.contains("grpc mock rejection"),
        "diagnostics: {text:?}"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, environment), "free env");
}

#[test]
fn fixture_reads_a_mode_set_after_construction() {
    let config = SidecarConfig::new(mock());
    // The forwarder spawns the child per accepted connection, so this reaches
    // it even though it is set after the fixture was built.
    config.set_mode("fail");
    let environment = alloc_env();
    let dbc = alloc_connect(environment);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "mock failure after connect");
    assert!(diagnostics(SQL_HANDLE_DBC, dbc).contains("mock"));

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, environment), "free env");
    config.clear_mode();
}

#[test]
fn fixture_writes_the_grpc_registry_key() {
    let config = DriverConfigFixture::with_sidecar(mock());
    assert_eq!(config.get("ProtocolType").as_deref(), Some("protobuf"));
    let endpoint = config.get("TransportEndpoint").expect("TransportEndpoint");
    assert!(
        endpoint.starts_with("https://127.0.0.1:"),
        "endpoint: {endpoint}"
    );
    assert_eq!(
        config.get("TransportTlsCa"),
        None,
        "the fixture selects trust roots through the test seam, not a key"
    );
    assert_eq!(
        config.get("TransportTlsServerName").as_deref(),
        Some("localhost")
    );
    let token = config
        .get("TransportTokenFile")
        .expect("TransportTokenFile");
    assert!(
        Path::new(&token).exists(),
        "token file {token} should exist"
    );
    assert_eq!(config.get("TransportType"), None);
    assert_eq!(config.get("SidecarCommand"), None);
    assert_eq!(config.get("IpcTimeoutMs"), None);
}

#[test]
fn a_stale_transport_tls_ca_is_ignored() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let pidfile = temp.path().join("pid.txt");
    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_REPORT", &report);
    env.set("MOCK_SIDECAR_PIDFILE", &pidfile);
    env.remove("MOCK_SIDECAR_MODE");

    let mock = MockGrpc::start();
    let config = mock.config();
    // ADR 0008 decision 1: a stale value is unknown, ignored, and selects no
    // roots. The seam's injected root is the only trust source.
    let stale = temp.path().join("stale-ca.pem");
    config.set("TransportTlsCa", &stale.display().to_string());

    let files = Files { report, pidfile };
    run_ok_path(
        &LibraryDriver::default(),
        &files,
        Expectations {
            report: true,
            pidfile: true,
            mock: true,
        },
    );
}

#[test]
fn fixture_ignores_the_retired_transport_variable() {
    let env = EnvGuard::new();
    env.set("FLEX_ODBC_TEST_TRANSPORT", "pipe");
    let config = SidecarConfig::new(mock());

    let environment = alloc_env();
    expect_success(
        free_handle(SQL_HANDLE_ENV, environment),
        "free env over the gRPC fixture",
    );
    let reported = config.reported();
    assert!(
        reported.contains("request hello"),
        "the gRPC mock should have served the handshake: {reported:?}"
    );
}

#[test]
fn the_forwarder_captures_a_spawned_childs_stderr() {
    let config = SidecarConfig::new(mock());
    let environment = alloc_env();
    // Allocating the environment accepts one connection, so the forwarder
    // spawns one child. Its startup line must reach the bounded tail.
    let tail = config.stderr_tail();
    assert!(
        tail.contains("grpc listening on"),
        "the bounded stderr capture is live: {tail:?}"
    );
    expect_success(free_handle(SQL_HANDLE_ENV, environment), "free env");
}

#[test]
fn retired_framing_mode_names_are_ignored() {
    let config = SidecarConfig::new(mock());
    config.set_mode("garbage");

    let environment = alloc_env();
    expect_success(
        free_handle(SQL_HANDLE_ENV, environment),
        "free env with a retired framing mode",
    );
    let reported = config.reported();
    assert!(
        reported.contains("request hello"),
        "a retired framing mode behaves as ok: {reported:?}"
    );
    config.clear_mode();
}
