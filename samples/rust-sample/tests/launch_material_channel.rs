//! End-to-end: the Rust sample reads launch material from its stdin before it
//! binds, and the listener accepts a token-authenticated TLS call.

// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]

use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::Code;
use flex_odbc_proto::tonic::Request as TonicRequest;
use flex_odbc_proto::tonic::metadata::AsciiMetadataValue;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{Request, request, response};

const TOKEN: &str = "launch-material-e2e-token";
const LISTEN_WAIT: Duration = Duration::from_secs(5);
const EXIT_WAIT: Duration = Duration::from_secs(10);
const CALL_WAIT: Duration = Duration::from_secs(5);

struct Material {
    cert_pem: String,
    key_pem: String,
}

fn mint() -> Material {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint a certificate");
    Material {
        cert_pem: cert.pem(),
        key_pem: signing_key.serialize_pem(),
    }
}

fn data_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data")
}

fn payload(blocks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for block in blocks {
        out.extend_from_slice(&(block.len() as u32).to_le_bytes());
        out.extend_from_slice(block);
    }
    out
}

fn key_fragment(key_pem: &str) -> &str {
    let body = key_pem.lines().nth(1).unwrap_or("");
    &body[..body.len().min(24)]
}

fn listening_addr(line: &str) -> SocketAddr {
    let addr = line.rsplit(' ').next().expect("the address is last");
    addr.parse().expect("the line ends with an address")
}

fn hello(request_id: u64) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(request::Body::Hello(Default::default())),
    }
}

fn authorized(request: Request, token: Option<&str>) -> TonicRequest<Request> {
    let mut request = TonicRequest::new(request);
    if let Some(token) = token {
        let value: AsciiMetadataValue = format!("Bearer {token}").parse().expect("ASCII metadata");
        request.metadata_mut().insert("authorization", value);
    }
    request
}

async fn connect(addr: SocketAddr, cert_pem: &str) -> SidecarClient<Channel> {
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(cert_pem))
        .domain_name("localhost");
    let endpoint = Endpoint::from_shared(format!("https://{addr}"))
        .expect("endpoint")
        .connect_timeout(CALL_WAIT)
        .tls_config(tls)
        .expect("client TLS");
    SidecarClient::new(endpoint.connect().await.expect("client connects"))
}

/// A spawned sidecar whose stderr is drained on a thread, killed and reaped on
/// drop so a regression cannot leave the test binary holding the build output.
struct Sidecar {
    child: Child,
    stderr: Arc<Mutex<Vec<String>>>,
    reader: Option<JoinHandle<()>>,
}

impl Sidecar {
    fn spawn(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rust-sidecar"))
            .args(args)
            .env("FLEX_ODBC_SAMPLE_DATA", data_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn rust-sidecar");
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let reader = child
            .stderr
            .take()
            .map(|pipe| drain(pipe, Arc::clone(&stderr)));
        Self {
            child,
            stderr,
            reader,
        }
    }

    fn write_stdin(&mut self, bytes: &[u8]) {
        let mut stdin = self.child.stdin.take().expect("stdin is piped");
        stdin.write_all(bytes).expect("write the payload");
        drop(stdin);
    }

    fn close_stdin(&mut self) {
        drop(self.child.stdin.take());
    }

    fn lines(&self) -> Vec<String> {
        self.stderr.lock().expect("stderr lock").clone()
    }

    fn wait_for_line(&self, needle: &str) -> Option<String> {
        let deadline = Instant::now() + LISTEN_WAIT;
        loop {
            if let Some(line) = self.lines().into_iter().find(|line| line.contains(needle)) {
                return Some(line);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_exit(&mut self) -> Option<ExitStatus> {
        let deadline = Instant::now() + EXIT_WAIT;
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn join_reader(&mut self) {
        if let Some(reader) = self.reader.take() {
            drop(reader.join());
        }
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
        if let Some(reader) = self.reader.take() {
            drop(reader.join());
        }
    }
}

fn drain(pipe: ChildStderr, lines: Arc<Mutex<Vec<String>>>) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines() {
            match line {
                Ok(line) => lines.lock().expect("stderr lock").push(line),
                Err(_) => break,
            }
        }
    })
}

#[test]
fn stdin_material_serves_a_token_authenticated_hello() {
    let material = mint();
    let mut sidecar = Sidecar::spawn(&["--launch-material-stdin", "--bind", "127.0.0.1:0"]);
    sidecar.write_stdin(&payload(&[
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ]));
    let line = sidecar
        .wait_for_line("grpc listening on")
        .expect("the sidecar prints its listening line");
    let addr = listening_addr(&line);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("client runtime");
    let mut client = runtime.block_on(connect(addr, &material.cert_pem));

    let response = runtime
        .block_on(client.call(authorized(hello(1), Some(TOKEN))))
        .expect("a token-authenticated hello");
    let reply = match response.into_inner().body {
        Some(response::Body::Hello(hello)) => hello,
        other => panic!("expected a hello reply, got {other:?}"),
    };
    assert_eq!(reply.implementation, "rust-sidecar");

    let error = runtime
        .block_on(client.call(authorized(hello(2), Some("wrong-token"))))
        .expect_err("a wrong token is rejected");
    assert_eq!(error.code(), Code::Unauthenticated);
}

#[test]
fn bad_stdin_material_exits_nonzero_without_a_listener() {
    let certificate = mint();
    let other = mint();
    let token = "s3cret-token-sentinel";
    let mut sidecar = Sidecar::spawn(&["--launch-material-stdin", "--bind", "127.0.0.1:0"]);
    sidecar.write_stdin(&payload(&[
        certificate.cert_pem.as_bytes(),
        other.key_pem.as_bytes(),
        token.as_bytes(),
    ]));

    let status = sidecar.wait_for_exit().expect("the sidecar exits");
    assert!(!status.success(), "a bad payload is a startup error");
    sidecar.join_reader();
    let stderr = sidecar.lines().join("\n");
    assert!(stderr.contains("launch material"));
    assert!(
        !stderr.contains(token),
        "the startup error must not echo the token"
    );
    let fragment = key_fragment(&other.key_pem);
    assert!(!fragment.is_empty());
    assert!(
        !stderr.contains(fragment),
        "the startup error must not echo key bytes"
    );
    assert!(!stderr.contains("grpc listening on"));
}

#[test]
fn stdin_material_rejects_file_flags() {
    let mut sidecar = Sidecar::spawn(&[
        "--launch-material-stdin",
        "--tls-cert",
        "cert.pem",
        "--tls-key",
        "key.pem",
        "--token-file",
        "token",
    ]);
    sidecar.close_stdin();

    let status = sidecar.wait_for_exit().expect("the sidecar exits");
    assert!(!status.success(), "the combination is a usage error");
    sidecar.join_reader();
    let stderr = sidecar.lines().join("\n");
    assert!(stderr.contains("usage: rust-sidecar"));
    assert!(stderr.contains("--launch-material-stdin"));
    assert!(stderr.contains("cannot be combined"));
    assert!(!stderr.contains("grpc listening on"));
}
