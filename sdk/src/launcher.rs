//! The process-wide registry of host-launched sidecars (ADR 0021).
//!
//! One entry serves every environment of one driver key, so one launched
//! process backs all of them. The entry owns the child, its chosen port, the
//! idle timer, and the relaunch path; an environment owns its own channel and
//! session exactly as with an operator-started sidecar.
//!
//! The global registry lock is held only for the map lookup or insert. Spawn,
//! dial, I/O, and channel work always happen after it is released, and the
//! per-entry state lock is never held across them either.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Child, ChildStderr};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::Engine;
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{ConfigError, IpcError, LaunchError, SidecarError};
use crate::platform;
use crate::secret::Secret;
use crate::sidecar::Sidecar;
use crate::sync::{CondvarExt, MutexExt};
use crate::transport::{GrpcClientPlan, LaunchPin, LaunchPlan};

/// The process-wide launcher key: the driver key only. Each host process has
/// its own entry and its own chosen port, so two applications do not collide.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct LaunchKey {
    pub(crate) driver: String,
}

/// The total spawn attempts one acquire makes when a child exits before it is
/// ready. The lost port is invisible to the application.
const MAX_LAUNCH_ATTEMPTS: usize = 3;

/// The bounded number of port draws when a drawn port is already excluded.
const MAX_PORT_DRAWS: usize = 8;

/// How often the readiness dial retries a connection-level failure.
const RETRY_INTERVAL: Duration = Duration::from_millis(25);

/// The bound on one readiness TCP probe.
const PROBE_TIMEOUT: Duration = Duration::from_millis(100);

/// How long a freshly spawned child may accept TCP before its TLS listener is
/// ready. Inside this window a connection-level failure is retried even when
/// the endpoint accepts; after it, an accepting endpoint with a failed TLS
/// handshake is a trust or TLS rejection and fails immediately.
const READINESS_SETTLE: Duration = Duration::from_secs(2);

/// The bind option the host appends to the configured launch arguments. The
/// host owns the loopback address and the per-spawn port, so the configured
/// arguments never name either.
const LAUNCH_BIND_FLAG: &str = "--bind";

/// The loopback address the host binds the child to.
const LAUNCH_BIND_HOST: &str = "127.0.0.1";

/// The bare flag the host appends to the launch arguments so the child reads
/// its authentication material from stdin (ADR 0021 decision 9).
const LAUNCH_MATERIAL_FLAG: &str = "--launch-material-stdin";

/// The newest redacted stderr bytes kept in the tail ring (ADR 0032 decision 3).
const STDERR_TAIL_MAX_BYTES: usize = 4096;

/// The newest lines kept in a stderr snapshot (ADR 0032 decision 3).
const STDERR_TAIL_MAX_LINES: usize = 20;

/// The largest read one stderr reader iteration takes (ADR 0032 decision 1).
const STDERR_READ_CHUNK_BYTES: usize = 4096;

/// The bounded mirror queue depth in chunks (ADR 0032 decision 1).
const STDERR_MIRROR_QUEUE_CHUNKS: usize = 16;

/// The one shared drain budget for a finish or non-consuming snapshot.
const STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// A held token prefix at least this long is redacted on mismatch or EOF.
const REDACTED_TOKEN_PREFIX_MIN: usize = 16;

/// The marker replacing the host-minted token's exact bytes.
const REDACTED_TOKEN: &str = "[redacted-token]";

/// The marker replacing a PEM block.
const REDACTED_PEM: &str = "[redacted-pem]";

/// The marker that starts a PEM block.
const PEM_BEGIN: &[u8] = b"-----BEGIN ";

/// The marker that ends a PEM block's body.
const PEM_END: &[u8] = b"-----END ";

/// The closing delimiter of a PEM end line.
const PEM_CLOSE: &[u8] = b"-----";

/// Encode 32 CSPRNG bytes as an unpadded base64url launch token and wipe the
/// entropy buffer.
fn encode_token(bytes: &mut [u8; 32]) -> String {
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes[..]);
    bytes.zeroize();
    token
}

/// Host-minted launch material: a fresh token, a self-signed loopback leaf, and
/// its PKCS#8 key (ADR 0021 decision 9). The private key is dropped after the
/// stdin write; the token and pin live in the launcher state for the child.
pub(crate) struct LaunchMaterial {
    cert_pem: Secret<Vec<u8>>,
    /// The private key; `None` after the launcher has written it and dropped it.
    key_pem: Option<Secret<Vec<u8>>>,
    token: Secret<String>,
    spki_sha256: [u8; 32],
}

impl LaunchMaterial {
    /// Mint a fresh token, self-signed leaf (SAN IP:127.0.0.1), and PKCS#8 key.
    pub(crate) fn mint() -> Result<Self, SidecarError> {
        let mut token_bytes = [0_u8; 32];
        if let Err(error) = getrandom::fill(&mut token_bytes) {
            token_bytes.zeroize();
            return Err(launch_material_error(format!(
                "the token could not be minted: {error}"
            )));
        }
        let token = encode_token(&mut token_bytes);

        let mut params = rcgen::CertificateParams::new(Vec::new()).map_err(|error| {
            launch_material_error(format!(
                "the server certificate parameters could not be prepared: {error}"
            ))
        })?;
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        // Pin the algorithm: rcgen's `generate()` default changed from P-256 to
        // P-384 in 0.14.12, and the leaf's signature algorithm is part of the
        // launch material contract.
        let signing_key =
            rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|error| {
                launch_material_error(format!(
                    "the server certificate key could not be generated: {error}"
                ))
            })?;
        let cert = params.self_signed(&signing_key).map_err(|error| {
            launch_material_error(format!(
                "the server certificate could not be generated: {error}"
            ))
        })?;
        let cert_pem = cert.pem().into_bytes();
        let key_pem = signing_key.serialize_pem().into_bytes();
        let spki_sha256 = spki_sha256_of(&cert_pem)?;

        Ok(Self {
            cert_pem: Secret::new(cert_pem),
            key_pem: Some(Secret::new(key_pem)),
            token: Secret::new(token),
            spki_sha256,
        })
    }

    pub(crate) fn token(&self) -> &Secret<String> {
        &self.token
    }

    /// SHA-256 over the leaf's DER SubjectPublicKeyInfo.
    pub(crate) fn spki_sha256(&self) -> [u8; 32] {
        self.spki_sha256
    }

    pub(crate) fn pin(&self) -> LaunchPin {
        LaunchPin::new(self.spki_sha256())
    }

    /// Three 4-byte little-endian length-prefixed blocks: cert, key, token.
    #[allow(clippy::expect_used)]
    // The key is present until `discard_key` runs after the frame is written.
    pub(crate) fn frame(&self) -> Secret<Vec<u8>> {
        let key = self
            .key_pem
            .as_ref()
            .expect("a material that has not been written still holds its key");
        let blocks: [&[u8]; 3] = [
            self.cert_pem.expose().as_slice(),
            key.expose().as_slice(),
            self.token.expose().as_bytes(),
        ];
        let mut framed = Vec::new();
        for block in blocks {
            framed.extend_from_slice(&(block.len() as u32).to_le_bytes());
            framed.extend_from_slice(block);
        }
        Secret::new(framed)
    }

    /// Zeroize and drop the private key once it has been written to the child.
    pub(crate) fn discard_key(&mut self) {
        self.key_pem = None;
    }

    #[cfg(test)]
    pub(crate) fn cert_pem(&self) -> &Secret<Vec<u8>> {
        &self.cert_pem
    }

    #[cfg(test)]
    pub(crate) fn key_pem(&self) -> &Secret<Vec<u8>> {
        self.key_pem
            .as_ref()
            .expect("a freshly minted material keeps its key")
    }
}

fn launch_material_error(reason: String) -> SidecarError {
    SidecarError::Config(ConfigError::LaunchMaterial { reason })
}

/// SHA-256 over the leaf's DER SubjectPublicKeyInfo.
fn spki_sha256_of(cert_pem: &[u8]) -> Result<[u8; 32], SidecarError> {
    let leaf = CertificateDer::pem_slice_iter(cert_pem)
        .next()
        .and_then(Result::ok)
        .ok_or_else(|| launch_material_error("the minted certificate is not PEM".to_owned()))?;
    let parsed = rustls::server::ParsedCertificate::try_from(&leaf).map_err(|_| {
        launch_material_error("the minted certificate could not be parsed".to_owned())
    })?;
    let digest = Sha256::digest(parsed.subject_public_key_info());
    let mut pin = [0_u8; 32];
    pin.copy_from_slice(&digest);
    Ok(pin)
}

/// The bounded ring of newest redacted stderr bytes (ADR 0032 decision 3).
struct StderrTail {
    bytes: Vec<u8>,
}

impl StderrTail {
    fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    fn push(&mut self, bytes: &[u8]) {
        if bytes.len() >= STDERR_TAIL_MAX_BYTES {
            self.bytes.clear();
            self.bytes
                .extend_from_slice(&bytes[bytes.len() - STDERR_TAIL_MAX_BYTES..]);
            return;
        }
        self.bytes.extend_from_slice(bytes);
        if self.bytes.len() > STDERR_TAIL_MAX_BYTES {
            let excess = self.bytes.len() - STDERR_TAIL_MAX_BYTES;
            self.bytes.drain(..excess);
        }
    }

    fn snapshot(&self) -> String {
        let decoded = String::from_utf8_lossy(&self.bytes);
        let cleaned: String = decoded
            .chars()
            .filter(|character| !character.is_control() || *character == '\n' || *character == '\t')
            .collect();
        let mut lines: Vec<&str> = cleaned.split('\n').collect();
        while lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.len() > STDERR_TAIL_MAX_LINES {
            lines.drain(..lines.len() - STDERR_TAIL_MAX_LINES);
        }
        let joined = lines.join("\n");
        if joined.len() <= STDERR_TAIL_MAX_BYTES {
            return joined;
        }
        let mut start = joined.len() - STDERR_TAIL_MAX_BYTES;
        while !joined.is_char_boundary(start) {
            start += 1;
        }
        joined[start..].to_owned()
    }
}

/// Where the redactor's PEM suppression is while inside a block.
enum PemScan {
    /// Suppressing until `-----END ` appears.
    SeekEnd { recent: Vec<u8> },
    /// Suppressing the end label until the closing `-----` appears.
    SeekClose { hyphens: usize },
}

/// Streaming redactor for the host-minted token and PEM blocks (ADR 0032
/// decision 2).
struct StderrRedactor {
    token: Zeroizing<Vec<u8>>,
    pending: Vec<u8>,
    in_pem: Option<PemScan>,
}

impl StderrRedactor {
    fn new(token: &[u8]) -> Self {
        Self {
            token: Zeroizing::new(token.to_vec()),
            pending: Vec::new(),
            in_pem: None,
        }
    }

    fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>) {
        self.pending.extend_from_slice(bytes);
        self.process(out);
    }

    fn finish(&mut self, out: &mut Vec<u8>) {
        self.process(out);
        let held = std::mem::take(&mut self.pending);
        if !held.is_empty() {
            let is_token_prefix = !self.token.is_empty()
                && held.len() < self.token.len()
                && self.token.starts_with(&held);
            if is_token_prefix && held.len() >= REDACTED_TOKEN_PREFIX_MIN {
                out.extend_from_slice(REDACTED_TOKEN.as_bytes());
            } else {
                out.extend_from_slice(&held);
            }
        }
        self.in_pem = None;
    }

    fn process(&mut self, out: &mut Vec<u8>) {
        let mut pos = 0usize;
        let mut in_pem = self.in_pem.take();
        loop {
            if let Some(mut scan) = in_pem.take() {
                if pos >= self.pending.len() {
                    in_pem = Some(scan);
                    break;
                }
                let byte = self.pending[pos];
                pos += 1;
                match &mut scan {
                    PemScan::SeekEnd { recent } => {
                        recent.push(byte);
                        if recent.ends_with(PEM_END) {
                            in_pem = Some(PemScan::SeekClose { hyphens: 0 });
                        } else {
                            if recent.len() >= PEM_END.len() {
                                let excess = recent.len() - (PEM_END.len() - 1);
                                recent.drain(..excess);
                            }
                            in_pem = Some(scan);
                        }
                    }
                    PemScan::SeekClose { hyphens } => {
                        if byte == b'-' {
                            *hyphens += 1;
                            if *hyphens >= PEM_CLOSE.len() {
                                in_pem = None;
                            } else {
                                in_pem = Some(scan);
                            }
                        } else {
                            *hyphens = 0;
                            in_pem = Some(scan);
                        }
                    }
                }
                continue;
            }
            if pos >= self.pending.len() {
                break;
            }
            let rest = &self.pending[pos..];
            let token_bytes: &[u8] = &self.token;
            let token_enabled = !token_bytes.is_empty();
            if token_enabled
                && rest.len() >= token_bytes.len()
                && &rest[..token_bytes.len()] == token_bytes
            {
                out.extend_from_slice(REDACTED_TOKEN.as_bytes());
                pos += token_bytes.len();
                continue;
            }
            if rest.len() >= PEM_BEGIN.len() && &rest[..PEM_BEGIN.len()] == PEM_BEGIN {
                out.extend_from_slice(REDACTED_PEM.as_bytes());
                pos += PEM_BEGIN.len();
                in_pem = Some(PemScan::SeekEnd { recent: Vec::new() });
                continue;
            }
            let token_alive =
                token_enabled && rest.len() < token_bytes.len() && token_bytes.starts_with(rest);
            let pem_alive = rest.len() < PEM_BEGIN.len() && PEM_BEGIN.starts_with(rest);
            if token_alive || pem_alive {
                break;
            }
            if token_enabled {
                let matched = rest
                    .iter()
                    .zip(token_bytes.iter())
                    .take_while(|(left, right)| left == right)
                    .count();
                if matched >= REDACTED_TOKEN_PREFIX_MIN {
                    out.extend_from_slice(REDACTED_TOKEN.as_bytes());
                    pos += matched;
                    continue;
                }
            }
            out.push(rest[0]);
            pos += 1;
        }
        if pos > 0 {
            self.pending.drain(..pos);
        }
        self.in_pem = in_pem;
    }
}

/// Completion flags shared by a capture's reader and mirror threads.
struct CaptureDone {
    reader: bool,
    mirror: bool,
}

/// The tail ring and completion flags shared by one capture's threads.
struct CaptureShared {
    tail: Mutex<StderrTail>,
    done: Mutex<CaptureDone>,
    done_cond: Condvar,
}

/// Wait until `done` is true or `deadline` passes.
fn wait_for_done<F>(shared: &CaptureShared, deadline: Instant, done: F) -> bool
where
    F: Fn(&CaptureDone) -> bool,
{
    let mut guard = shared.done.lock_recover();
    loop {
        if done(&guard) {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let (next, _) = shared.done_cond.wait_timeout_recover(guard, deadline - now);
        guard = next;
    }
}

/// The host's stderr capture for one launched child (ADR 0032 decision 1).
struct StderrCapture {
    shared: Arc<CaptureShared>,
    reader: Option<JoinHandle<()>>,
    mirror: Option<JoinHandle<()>>,
}

impl StderrCapture {
    fn start(stderr: ChildStderr, token: &[u8]) -> Result<Self, SidecarError> {
        Self::start_with_mirror(stderr, token, platform::host_stderr_mirror())
    }

    fn start_with_mirror(
        stderr: ChildStderr,
        token: &[u8],
        sink: Box<dyn Write + Send>,
    ) -> Result<Self, SidecarError> {
        let shared = Arc::new(CaptureShared {
            tail: Mutex::new(StderrTail::new()),
            done: Mutex::new(CaptureDone {
                reader: false,
                mirror: false,
            }),
            done_cond: Condvar::new(),
        });
        let (sender, receiver) =
            std::sync::mpsc::sync_channel::<Vec<u8>>(STDERR_MIRROR_QUEUE_CHUNKS);
        let mirror_shared = Arc::clone(&shared);
        let mirror = std::thread::Builder::new()
            .name("flex-odbc-launch-stderr-mirror".to_owned())
            .spawn(move || {
                let mut sink = sink;
                for chunk in receiver {
                    drop(sink.write_all(&chunk));
                }
                let mut done = mirror_shared.done.lock_recover();
                done.mirror = true;
                mirror_shared.done_cond.notify_all();
            })
            .map_err(|error| {
                SidecarError::Config(ConfigError::StderrCapture {
                    reason: format!("the stderr mirror thread could not be started: {error}"),
                })
            })?;
        let token = Zeroizing::new(token.to_vec());
        let reader_shared = Arc::clone(&shared);
        let reader = std::thread::Builder::new()
            .name("flex-odbc-launch-stderr-reader".to_owned())
            .spawn(move || {
                let mut stderr = stderr;
                let mut redactor = StderrRedactor::new(&token);
                let mut buffer = [0_u8; STDERR_READ_CHUNK_BYTES];
                let mut redacted = Vec::new();
                loop {
                    match stderr.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            redacted.clear();
                            redactor.push(&buffer[..read], &mut redacted);
                            if !redacted.is_empty() {
                                reader_shared.tail.lock_recover().push(&redacted);
                                drop(sender.try_send(redacted.clone()));
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                redacted.clear();
                redactor.finish(&mut redacted);
                if !redacted.is_empty() {
                    reader_shared.tail.lock_recover().push(&redacted);
                    drop(sender.try_send(redacted));
                }
                drop(sender);
                let mut done = reader_shared.done.lock_recover();
                done.reader = true;
                reader_shared.done_cond.notify_all();
            });
        let reader = match reader {
            Ok(handle) => handle,
            Err(error) => {
                // The failed spawn dropped the closure and its sender, closing
                // the mirror channel so the mirror thread exits.
                drop(mirror.join());
                return Err(SidecarError::Config(ConfigError::StderrCapture {
                    reason: format!("the stderr reader thread could not be started: {error}"),
                }));
            }
        };
        Ok(Self {
            shared,
            reader: Some(reader),
            mirror: Some(mirror),
        })
    }

    fn snapshot(&self) -> String {
        self.shared.tail.lock_recover().snapshot()
    }

    fn snapshot_after_drain(&self) -> String {
        let deadline = Instant::now() + STDERR_DRAIN_TIMEOUT;
        let _ = wait_for_done(&self.shared, deadline, |done| done.reader);
        self.snapshot()
    }

    fn finish(mut self) -> String {
        let deadline = Instant::now() + STDERR_DRAIN_TIMEOUT;
        if wait_for_done(&self.shared, deadline, |done| done.reader) {
            if let Some(handle) = self.reader.take() {
                drop(handle.join());
            }
        } else {
            drop(self.reader.take());
        }
        if wait_for_done(&self.shared, deadline, |done| done.mirror) {
            if let Some(handle) = self.mirror.take() {
                drop(handle.join());
            }
        } else {
            drop(self.mirror.take());
        }
        self.snapshot()
    }
}

/// Why a write to the child's launch-material stdin failed.
#[derive(Debug, PartialEq, Eq)]
enum StdinWriteFailure {
    ChildExited { exit_code: Option<i32> },
    MaterialDefect,
}

/// Classify a stdin write failure by checking whether the child already
/// exited (ADR 0032 decision 3).
fn classify_stdin_write_failure(child: &mut Child) -> StdinWriteFailure {
    match child.try_wait() {
        Ok(Some(status)) => StdinWriteFailure::ChildExited {
            exit_code: status.code(),
        },
        Ok(None) | Err(_) => StdinWriteFailure::MaterialDefect,
    }
}

/// The fixed values of one launched entry; they never change for a key.
#[derive(Clone)]
struct LaunchSpec {
    executable: PathBuf,
    args: Option<String>,
    launch_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
    sha256: Option<[u8; 32]>,
}

impl LaunchSpec {
    fn from_plan(plan: &LaunchPlan) -> Self {
        Self {
            executable: plan.executable.clone(),
            args: plan.args.clone(),
            launch_timeout: plan.launch_timeout,
            idle_timeout: plan.idle_timeout,
            sha256: plan.sha256,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RunState {
    /// No child is running; the next acquire spawns one.
    Gone,
    /// One acquire claimed the spawn and is running it.
    Spawning,
    /// The child is alive.
    Running,
}

/// One live child together with the host's stderr capture for it.
struct RunningChild {
    child: Child,
    stderr: StderrCapture,
}

/// The channel operations the launcher's idle stop needs, so the launcher does
/// not depend on the ODBC handle module.
pub(crate) trait LauncherChannel: Send + Sync {
    fn is_idle(&self) -> bool;
    fn claim_process_stop(&self) -> bool;
    fn release_process_stop_claim(&self);
    fn close_for_process_stop(&self);
}

struct EntryState {
    run: RunState,
    child: Option<RunningChild>,
    spec: LaunchSpec,
    /// The port the live child was told to bind.
    port: Option<u16>,
    /// The material minted for the live child; `None` when no child is running.
    material: Option<Arc<LaunchMaterial>>,
    /// The most recently stopped child's port; a new spawn never reuses it.
    last_port: Option<u16>,
    /// Every channel installed for this key, for the process idle stop.
    channels: Vec<Weak<dyn LauncherChannel>>,
    /// Connected connections across every environment of this key.
    connected: usize,
    /// The instant the idle stop fires; `None` is unarmed or disabled.
    idle_deadline: Option<Instant>,
    /// An idle stop is closing channels and terminating the child.
    stopping: bool,
    /// When the current child was spawned, for the TLS readiness settle.
    started_at: Option<Instant>,
    /// Environments currently spawning, dialing, or handshaking. The idle stop
    /// must not end a process that is still being established.
    establishing: usize,
}

/// One launched process and its idle timer.
struct Entry {
    state: Mutex<EntryState>,
    changed: Condvar,
    idle_thread: Mutex<Option<JoinHandle<()>>>,
}

impl Entry {
    fn new(spec: LaunchSpec) -> Self {
        Self {
            state: Mutex::new(EntryState {
                run: RunState::Gone,
                child: None,
                spec,
                port: None,
                material: None,
                last_port: None,
                channels: Vec::new(),
                connected: 0,
                idle_deadline: None,
                stopping: false,
                started_at: None,
                establishing: 0,
            }),
            changed: Condvar::new(),
            idle_thread: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, EntryState> {
        self.state.lock_recover()
    }

    /// The readiness deadline this entry's spawned children use.
    fn launch_timeout(&self) -> Option<Duration> {
        self.lock().spec.launch_timeout
    }

    fn wait<'a>(&self, state: MutexGuard<'a, EntryState>) -> MutexGuard<'a, EntryState> {
        self.changed.wait_recover(state)
    }

    fn wait_timeout<'a>(
        &self,
        state: MutexGuard<'a, EntryState>,
        timeout: Duration,
    ) -> MutexGuard<'a, EntryState> {
        self.changed.wait_timeout_recover(state, timeout).0
    }

    fn start_idle_thread(self: &Arc<Self>) {
        if self.lock().spec.idle_timeout.is_none() {
            return;
        }
        // The idle thread is process-lifetime, so the module must stay mapped.
        if let Err(error) = crate::platform::pin_module(crate::platform::PinSite::Launcher) {
            crate::trace::warn(format_args!(
                "flex-odbc: could not pin the host module: {error}"
            ));
            return;
        }
        let weak = Arc::downgrade(self);
        match std::thread::Builder::new()
            .name("flex-odbc-launch-idle".to_owned())
            .spawn(move || idle_loop(&weak))
        {
            Ok(handle) => *lock(&self.idle_thread) = Some(handle),
            Err(error) => {
                crate::trace::warn(format_args!(
                    "flex-odbc: could not start the launch idle timer: {error}"
                ));
            }
        }
    }
}

/// The outcome of ensuring a live child.
enum Ensured {
    /// This acquire spawned the child and owns its failure handling.
    Spawned,
    /// Another acquire had already spawned it; a dial failure is not a launch
    /// failure and must not stop the shared process.
    AlreadyRunning,
}

/// The diagnostic record of one failed launch attempt.
#[derive(Debug, PartialEq, Eq)]
struct AttemptFailure {
    exit_code: Option<i32>,
    tail: String,
    /// Whether the child had already exited when the failure was observed;
    /// `false` means it was still alive and the host terminated it.
    exited: bool,
}

/// Why a readiness dial failed.
enum DialFailure {
    /// The child exited before it became ready. A child this acquire spawned
    /// is reaped and retried on a new port; an already-running child is not
    /// respawned.
    ChildExited(AttemptFailure),
    /// The readiness deadline expired with a live child; no new port is drawn.
    Deadline,
    /// The presented leaf did not match the minted pin. The child is the wrong
    /// process, so a fresh spawn is attempted within the cap.
    PinMismatch,
    /// A local defect, a TLS trust or authentication rejection, or a thread
    /// failure. Never retried.
    Fatal(SidecarError),
}

impl DialFailure {
    fn into_error(self, launch_timeout: Option<Duration>) -> SidecarError {
        match self {
            Self::ChildExited(failure) => SidecarError::Launch(LaunchError::ChildExited {
                exit_code: failure.exit_code,
                tail: failure.tail,
            }),
            Self::Deadline => launch_timeout_error(launch_timeout),
            Self::PinMismatch => SidecarError::Launch(LaunchError::PinMismatch),
            Self::Fatal(error) => error,
        }
    }
}

static REGISTRY: OnceLock<Mutex<HashMap<LaunchKey, Arc<Entry>>>> = OnceLock::new();

#[cfg(test)]
static TEST_RELEASES: OnceLock<Mutex<HashMap<LaunchKey, usize>>> = OnceLock::new();

#[cfg(test)]
fn test_releases() -> &'static Mutex<HashMap<LaunchKey, usize>> {
    TEST_RELEASES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Test-only: how many times `release` ran for `key`.
#[cfg(test)]
pub(crate) fn test_release_count(key: &LaunchKey) -> usize {
    lock(test_releases()).get(key).copied().unwrap_or(0)
}

/// Test-only: the launcher entry's connected-connection count for `key`.
#[cfg(test)]
pub(crate) fn test_connected_count(key: &LaunchKey) -> Option<usize> {
    lookup(key).map(|entry| entry.lock().connected)
}

/// Test-only: the launcher entry's in-progress establishment count for `key`.
#[cfg(test)]
pub(crate) fn test_establishing_count(key: &LaunchKey) -> Option<usize> {
    lookup(key).map(|entry| entry.lock().establishing)
}

/// Test-only: create the entry for `plan` without spawning a child.
#[cfg(test)]
pub(crate) fn test_create_entry(plan: &LaunchPlan) {
    let _ = entry_for(plan);
}

fn registry() -> &'static Mutex<HashMap<LaunchKey, Arc<Entry>>> {
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_recover()
}

fn lookup(key: &LaunchKey) -> Option<Arc<Entry>> {
    lock(registry()).get(key).cloned()
}

/// Look up or create the entry for a launch plan. The registry lock is held
/// only for the map operation.
fn entry_for(plan: &LaunchPlan) -> Arc<Entry> {
    let mut map = lock(registry());
    if let Some(entry) = map.get(&plan.key) {
        return Arc::clone(entry);
    }
    let entry = Arc::new(Entry::new(LaunchSpec::from_plan(plan)));
    map.insert(plan.key.clone(), Arc::clone(&entry));
    drop(map);
    entry.start_idle_thread();
    entry
}

/// Acquire a sidecar for one environment. In launch mode this chooses a
/// port, spawns the child if needed, dials it under the readiness deadline,
/// and retries on a fresh port when the child exits before it is ready.
pub(crate) fn acquire(plan: &GrpcClientPlan) -> Result<Arc<Sidecar>, SidecarError> {
    let Some(launch) = plan.launch.as_ref() else {
        return Sidecar::connect_grpc(plan).map(Arc::new);
    };
    let entry = entry_for(launch);
    let launch_timeout = entry.launch_timeout();
    let deadline = launch_timeout.map(|timeout| Instant::now() + timeout);
    let mut tried: Vec<u16> = Vec::new();
    let mut attempts = 0;
    loop {
        if deadline_expired(deadline) {
            return Err(launch_timeout_error(launch_timeout));
        }
        let (ensured, port, material) = entry.ensure_running(&tried)?;
        tried.push(port);
        let spawned = matches!(&ensured, Ensured::Spawned);
        let dial = plan.for_launch_dial(port, material.token().clone(), material.pin());
        match entry.dial(&dial, &ensured, deadline, &material) {
            Ok(sidecar) => return Ok(sidecar),
            Err(DialFailure::ChildExited(failure)) if spawned => {
                attempts += 1;
                // Terminate and reap the failed child, record its port, and
                // draw a new one (with fresh material) for the next attempt.
                // The deadline path already consumed the child and carries
                // its diagnostic here; otherwise fail_launch reports it.
                let failure = entry.fail_launch(&material).unwrap_or(failure);
                let expired = deadline_expired(deadline);
                if attempts >= MAX_LAUNCH_ATTEMPTS || expired {
                    return Err(SidecarError::Launch(LaunchError::NotReady {
                        attempts: attempts as u32,
                        exit_code: failure.exit_code,
                        tail: failure.tail,
                    }));
                }
            }
            Err(DialFailure::PinMismatch) if spawned => {
                attempts += 1;
                // A pin mismatch does not consume the child in `dial`; reap
                // it here and draw a new port for the next attempt.
                let failure = entry.fail_launch(&material).unwrap_or(AttemptFailure {
                    exit_code: None,
                    tail: String::new(),
                    exited: false,
                });
                if attempts >= MAX_LAUNCH_ATTEMPTS {
                    return Err(SidecarError::Launch(LaunchError::NotReady {
                        attempts: attempts as u32,
                        exit_code: failure.exit_code,
                        tail: failure.tail,
                    }));
                }
            }
            Err(other) => return Err(other.into_error(launch_timeout)),
        }
    }
}

/// The launch error for a readiness deadline that expired.
fn launch_timeout_error(launch_timeout: Option<Duration>) -> SidecarError {
    SidecarError::Launch(LaunchError::Timeout {
        timeout_ms: launch_timeout.map_or(0, |timeout| timeout.as_millis()),
    })
}

/// Whether the readiness deadline has passed. A test hook can force expiry so
/// the deadline-expired child-exit branch runs deterministically.
fn deadline_expired(deadline: Option<Instant>) -> bool {
    #[cfg(test)]
    if test_hooks::take_deadline_expired() {
        return true;
    }
    deadline.is_some_and(|deadline| Instant::now() >= deadline)
}

/// Test-only seam for the deadline-expired child-exit branch of `acquire`.
#[cfg(test)]
mod test_hooks {
    use std::sync::atomic::{AtomicBool, Ordering};

    static EXPIRE_ON_CHILD_EXIT: AtomicBool = AtomicBool::new(false);
    static DEADLINE_EXPIRED: AtomicBool = AtomicBool::new(false);

    /// Arm the hook: the next child-exit observation reports the deadline as
    /// expired.
    pub(super) fn arm_expire_on_child_exit() {
        EXPIRE_ON_CHILD_EXIT.store(true, Ordering::SeqCst);
    }

    /// Clear both hook states.
    pub(super) fn disarm() {
        EXPIRE_ON_CHILD_EXIT.store(false, Ordering::SeqCst);
        DEADLINE_EXPIRED.store(false, Ordering::SeqCst);
    }

    /// Record a child exit, arming deadline expiry when the hook is armed.
    pub(super) fn on_child_exit() {
        if EXPIRE_ON_CHILD_EXIT.swap(false, Ordering::SeqCst) {
            DEADLINE_EXPIRED.store(true, Ordering::SeqCst);
        }
    }

    /// Consume a pending forced deadline expiry.
    pub(super) fn take_deadline_expired() -> bool {
        DEADLINE_EXPIRED.swap(false, Ordering::SeqCst)
    }
}

/// Mark one environment's establishment in progress, so the idle stop does not
/// end the child between spawn and channel install. Dropping the guard ends it.
pub(crate) struct Establishing {
    entry: Arc<Entry>,
}

impl Drop for Establishing {
    fn drop(&mut self) {
        let mut state = self.entry.lock();
        state.establishing = state.establishing.saturating_sub(1);
        // The handshake is a request in flight, so the idle interval starts
        // when the last establishment ends rather than running down while the
        // environment is still spawning, dialing, or handshaking.
        if state.establishing == 0
            && !state.stopping
            && state.run == RunState::Running
            && state.connected == 0
        {
            state.idle_deadline = state
                .spec
                .idle_timeout
                .map(|timeout| Instant::now() + timeout);
        }
        self.entry.changed.notify_all();
    }
}

/// Hold the idle stop off for the environment that is establishing `plan`.
pub(crate) fn establishing(plan: &LaunchPlan) -> Establishing {
    let entry = entry_for(plan);
    {
        let mut state = entry.lock();
        state.establishing = state.establishing.saturating_add(1);
    }
    Establishing { entry }
}

impl Entry {
    /// Ensure a live child, choosing a port and spawning one (or a
    /// replacement) when needed. A live child keeps its port.
    ///
    /// `exclude` names the ports this acquire already tried; the draw also
    /// excludes the most recently stopped child's port, so a relaunch never
    /// reuses it.
    #[allow(clippy::expect_used)]
    // A running child always has its port and minted material; the state
    // machine clears both when it records `Gone`.
    fn ensure_running(
        self: &Arc<Self>,
        exclude: &[u16],
    ) -> Result<(Ensured, u16, Arc<LaunchMaterial>), SidecarError> {
        loop {
            let (spec, excluded) = {
                let mut state = self.lock();
                match state.run {
                    RunState::Running => {
                        // The idle thread takes the child before it records
                        // `Gone`; wait for the stop to finish instead of
                        // dialing an endpoint it is tearing down.
                        if state.stopping || state.child.is_none() {
                            state = self.wait(state);
                            continue;
                        }
                        if !state
                            .child
                            .as_mut()
                            .is_some_and(|running| platform::child_exited(&mut running.child))
                        {
                            let port = state.port.expect("a running child was told its port");
                            let material = state
                                .material
                                .clone()
                                .expect("a running child has its minted material");
                            return Ok((Ensured::AlreadyRunning, port, material));
                        }
                        // A crashed shared process: record its port and launch
                        // a replacement for this environment.
                        state.run = RunState::Gone;
                        state.last_port = state.port.take();
                        state.material = None;
                        state.idle_deadline = None;
                    }
                    RunState::Spawning => {
                        state = self.wait(state);
                        continue;
                    }
                    RunState::Gone => {}
                }
                let mut excluded = exclude.to_vec();
                excluded.extend(state.last_port);
                state.run = RunState::Spawning;
                (state.spec.clone(), excluded)
            };
            self.reap_exited();
            let port = match choose_loopback_port(&excluded) {
                Ok(port) => port,
                Err(error) => {
                    let mut state = self.lock();
                    state.run = RunState::Gone;
                    self.changed.notify_all();
                    return Err(error);
                }
            };
            let spawned = spawn(&spec, port);
            let mut state = self.lock();
            match spawned {
                Ok((child, stderr, material)) => {
                    state.child = Some(RunningChild { child, stderr });
                    state.run = RunState::Running;
                    state.port = Some(port);
                    state.material = Some(Arc::clone(&material));
                    state.started_at = Some(Instant::now());
                    state.idle_deadline = spec.idle_timeout.map(|timeout| Instant::now() + timeout);
                    self.changed.notify_all();
                    return Ok((Ensured::Spawned, port, material));
                }
                Err(error) => {
                    state.run = RunState::Gone;
                    state.material = None;
                    state.started_at = None;
                    state.idle_deadline = None;
                    self.changed.notify_all();
                    return Err(error);
                }
            }
        }
    }

    /// Take and reap a child that already exited, recording its port so the
    /// replacement draws a new one. No lock is held across the reap.
    fn reap_exited(&self) {
        let child = {
            let mut state = self.lock();
            let child = state.child.take();
            if child.is_some() {
                state.last_port = state.port.take().or(state.last_port);
                state.material = None;
            }
            child
        };
        if let Some(mut running) = child {
            platform::terminate_child(&mut running.child);
            drop(running.stderr.finish());
        }
    }

    /// Dial the endpoint, retrying only connection-level failures under the
    /// readiness deadline. Stops as soon as the child exits, and fails a TLS
    /// trust or authentication rejection immediately.
    fn dial(
        self: &Arc<Self>,
        plan: &GrpcClientPlan,
        ensured: &Ensured,
        deadline: Option<Instant>,
        material: &Arc<LaunchMaterial>,
    ) -> Result<Arc<Sidecar>, DialFailure> {
        loop {
            if self.child_has_exited() {
                #[cfg(test)]
                test_hooks::on_child_exit();
                return Err(DialFailure::ChildExited(self.child_exit_failure(ensured)));
            }
            match Sidecar::connect_grpc(plan) {
                Ok(sidecar) => return Ok(Arc::new(sidecar)),
                Err(error) => {
                    // A leaf that did not match the minted pin means the child
                    // is the wrong process: a failed attempt, never a
                    // system-store fallback.
                    if plan.pin.as_ref().is_some_and(LaunchPin::recorded_mismatch) {
                        return Err(DialFailure::PinMismatch);
                    }
                    // Only a failed channel/TLS handshake is retryable; a local
                    // defect, an authentication rejection, or a thread failure
                    // is final.
                    let retryable = matches!(&error, SidecarError::Connect(IpcError::Closed));
                    // A freshly spawned child may accept TCP before its TLS
                    // listener is ready; retry inside the settle window even
                    // when the endpoint accepts. Once the process has had that
                    // time, an accepting endpoint with a failed handshake is a
                    // trust or TLS rejection and fails immediately.
                    let settling = self
                        .lock()
                        .started_at
                        .is_some_and(|started| started.elapsed() < READINESS_SETTLE);
                    if !retryable || (endpoint_accepts(plan) && !settling) {
                        if matches!(ensured, Ensured::Spawned) {
                            drop(self.fail_launch(material));
                        }
                        return Err(DialFailure::Fatal(error));
                    }
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        if matches!(ensured, Ensured::Spawned) {
                            return Err(self.deadline_failure(material));
                        }
                        return Err(DialFailure::Fatal(error));
                    }
                    std::thread::sleep(RETRY_INTERVAL);
                }
            }
        }
    }

    /// Build the `ChildExited` diagnostic for the dial path. A spawned child is
    /// consumed and logged by `fail_launch`; an already-running child is
    /// snapshotted without consuming the capture and logged here.
    fn child_exit_failure(&self, ensured: &Ensured) -> AttemptFailure {
        if matches!(ensured, Ensured::Spawned) {
            return AttemptFailure {
                exit_code: None,
                tail: String::new(),
                exited: true,
            };
        }
        let (running, spec) = {
            let mut state = self.lock();
            let spec = state.spec.clone();
            (state.child.take(), spec)
        };
        let Some(mut running) = running else {
            return AttemptFailure {
                exit_code: None,
                tail: String::new(),
                exited: true,
            };
        };
        let exit_code = platform::child_exit_code(&mut running.child);
        let tail = running.stderr.snapshot_after_drain();
        log_launch_failure(&spec, exit_code, &tail);
        let mut leftover = None;
        {
            let mut state = self.lock();
            if state.run == RunState::Running && state.child.is_none() {
                state.child = Some(running);
            } else {
                leftover = Some(running);
            }
            self.changed.notify_all();
        }
        if let Some(mut running) = leftover {
            platform::terminate_child(&mut running.child);
            drop(running.stderr.finish());
        }
        AttemptFailure {
            exit_code,
            tail,
            exited: true,
        }
    }

    fn child_has_exited(&self) -> bool {
        let mut state = self.lock();
        state
            .child
            .as_mut()
            .is_some_and(|running| platform::child_exited(&mut running.child))
    }

    /// Resolve the readiness-deadline branch for a spawned attempt. The child
    /// may have exited just as the deadline expired; report its exit so
    /// `acquire` retries and surfaces `NotReady`. A child still alive at the
    /// deadline is terminated and reported as `Deadline`.
    fn deadline_failure(&self, material: &Arc<LaunchMaterial>) -> DialFailure {
        match self.fail_launch(material) {
            Some(failure) if failure.exited => DialFailure::ChildExited(failure),
            _ => DialFailure::Deadline,
        }
    }

    /// Terminate and reap the child after a launch failure and record the
    /// process gone, so the next attempt spawns fresh on a new port.
    ///
    /// Bound to the attempt's minted material: a concurrent acquire that has
    /// already replaced the child leaves the replacement untouched and returns
    /// `None`; an attempt whose matching child was already taken is stale too
    /// and returns `None` without emitting a diagnostic line.
    fn fail_launch(&self, material: &Arc<LaunchMaterial>) -> Option<AttemptFailure> {
        let (mut running, spec) = {
            let mut state = self.lock();
            if !state
                .material
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, material))
            {
                return None;
            }
            let running = state.child.take()?;
            state.run = RunState::Gone;
            state.last_port = state.port.take();
            state.material = None;
            state.started_at = None;
            state.idle_deadline = None;
            self.changed.notify_all();
            (running, state.spec.clone())
        };
        let status = platform::child_exit_status(&mut running.child);
        let exited = status.is_some();
        let exit_code = status.and_then(|status| status.code());
        if !exited {
            platform::terminate_child(&mut running.child);
        }
        let tail = running.stderr.finish();
        log_launch_failure(&spec, exit_code, &tail);
        Some(AttemptFailure {
            exit_code,
            tail,
            exited,
        })
    }

    /// A channel claim failed because the channel was busy: undo the stop
    /// decision but keep the idle deadline exactly as a concurrent completion
    /// re-armed it. The loop re-checks the expired deadline after the notify
    /// and waits for the next completion, so the stop is never lost.
    fn defer_stop(&self) {
        let mut state = self.lock();
        state.stopping = false;
        self.changed.notify_all();
    }
}

/// The one host diagnostic line for a failed launch attempt (ADR 0032
/// decision 4), without the trailing newline.
fn launch_failure_diagnostic(spec: &LaunchSpec, exit_code: Option<i32>, tail: &str) -> String {
    let args = spec
        .args
        .as_deref()
        .filter(|args| !args.trim().is_empty())
        .unwrap_or("(none)");
    let code = match exit_code {
        Some(code) => code.to_string(),
        None => "unknown".to_owned(),
    };
    let tail = if tail.is_empty() { "(empty)" } else { tail };
    format!(
        "flex-odbc: launched sidecar failed: executable={} args={args} exit code={code} stderr={tail}",
        spec.executable.display()
    )
}

/// Emit the host diagnostic line for a failed launch attempt.
fn log_launch_failure(spec: &LaunchSpec, exit_code: Option<i32>, tail: &str) {
    let line = launch_failure_diagnostic(spec, exit_code, tail);
    crate::trace::warn(format_args!("{line}"));
}

/// Spawn the child with the configured arguments followed by the host-owned
/// `--bind 127.0.0.1:<port>` and the bare launch-material flag, start its
/// stderr capture, write the minted material to the child's stdin, and assign
/// it to the host-exit job. The private key is dropped after the write; only
/// the token and pin remain in the returned material. A nesting refusal is
/// reported and is not fatal.
fn spawn(
    spec: &LaunchSpec,
    port: u16,
) -> Result<(Child, StderrCapture, Arc<LaunchMaterial>), SidecarError> {
    let guard = crate::config::recheck_launch_path(&spec.executable, spec.sha256)?;
    let args = launch_args(spec.args.as_deref(), port);

    let mut material = LaunchMaterial::mint()?;
    let framed = material.frame();
    let spawned = platform::spawn_child(&spec.executable, Some(&args));
    // The executable and immediate-parent handles stay held through the spawn.
    drop(guard);
    let platform::SpawnedChild {
        mut child,
        mut stdin,
        stderr,
    } = spawned.map_err(|error| {
        crate::trace::warn(format_args!(
            "flex-odbc: could not start the launched sidecar {}: {error}",
            spec.executable.display()
        ));
        SidecarError::Config(ConfigError::InvalidLaunchPath {
            value: spec.executable.display().to_string(),
            reason: "the sidecar process could not be started",
        })
    })?;

    if let Err(error) = crate::platform::pin_module(crate::platform::PinSite::Launcher) {
        drop(stdin);
        platform::terminate_child(&mut child);
        return Err(SidecarError::Config(ConfigError::StderrCapture {
            reason: format!("the host module could not be pinned: {error}"),
        }));
    }

    let stderr = match StderrCapture::start(stderr, material.token().expose().as_bytes()) {
        Ok(capture) => capture,
        Err(error) => {
            drop(stdin);
            platform::terminate_child(&mut child);
            return Err(error);
        }
    };

    if let Err(error) = stdin.write_all(framed.expose()) {
        match classify_stdin_write_failure(&mut child) {
            StdinWriteFailure::ChildExited { .. } => {}
            StdinWriteFailure::MaterialDefect => {
                drop(stdin);
                platform::terminate_child(&mut child);
                drop(stderr.finish());
                return Err(launch_material_error(format!(
                    "the launch material could not be written to the sidecar's stdin: {error}"
                )));
            }
        }
    }
    drop(stdin);
    drop(framed);
    material.discard_key();

    if let Err(error) = platform::keep_child_on_host_exit(&child) {
        crate::trace::warn(format_args!(
            "flex-odbc: could not keep the launched sidecar in the host job: {error}"
        ));
    }
    Ok((child, stderr, Arc::new(material)))
}

/// The full argument text passed to the child: the configured arguments
/// verbatim (when any), then the host-owned loopback bind and the
/// launch-material flag. The configured arguments are never expanded or
/// rewritten.
fn launch_args(args: Option<&str>, port: u16) -> String {
    let mut command = String::new();
    if let Some(args) = args.filter(|args| !args.trim().is_empty()) {
        command.push_str(args);
        command.push(' ');
    }
    command.push_str(LAUNCH_BIND_FLAG);
    command.push(' ');
    command.push_str(LAUNCH_BIND_HOST);
    command.push(':');
    command.push_str(&port.to_string());
    command.push(' ');
    command.push_str(LAUNCH_MATERIAL_FLAG);
    command
}

/// Bind a loopback listener on port 0, read the assigned port, and release the
/// listener before the child binds. The draw re-draws, a bounded number of
/// times, when the port is in `exclude`. A bind failure is a local launch
/// defect (`IM001`), not retried.
fn choose_loopback_port(exclude: &[u16]) -> Result<u16, SidecarError> {
    let unavailable =
        |reason: String| SidecarError::Config(ConfigError::LaunchPortUnavailable { reason });
    for _ in 0..MAX_PORT_DRAWS {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| unavailable(error.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|error| unavailable(error.to_string()))?
            .port();
        drop(listener);
        if !exclude.contains(&port) {
            return Ok(port);
        }
    }
    Err(unavailable(format!(
        "no distinct port after {MAX_PORT_DRAWS} draws"
    )))
}

/// Whether the endpoint accepts a TCP connection, which means the listener is
/// ready and a remaining failure is at the TLS layer.
fn endpoint_accepts(plan: &GrpcClientPlan) -> bool {
    let Ok(addresses) = (plan.uri_host.as_str(), plan.port).to_socket_addrs() else {
        return false;
    };
    for address in addresses {
        if std::net::TcpStream::connect_timeout(&address, PROBE_TIMEOUT).is_ok() {
            return true;
        }
    }
    false
}

/// Register a channel so the process idle stop can close it. A first install
/// also restarts the idle grace: the process is ready only now, so a slow
/// startup must not count against the grace.
pub(crate) fn register_channel(key: &LaunchKey, channel: Weak<dyn LauncherChannel>) {
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    state
        .channels
        .retain(|registered| registered.strong_count() > 0);
    if !state
        .channels
        .iter()
        .any(|registered| Weak::ptr_eq(registered, &channel))
    {
        state.channels.push(channel);
    }
    if state.run == RunState::Running {
        state.idle_deadline = state
            .spec
            .idle_timeout
            .map(|timeout| Instant::now() + timeout);
    }
    entry.changed.notify_all();
}

/// A connection opened: cancel the idle stop and count it.
pub(crate) fn connection_opened(key: &LaunchKey) {
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    state.connected = state.connected.saturating_add(1);
    state.idle_deadline = None;
    entry.changed.notify_all();
}

/// A connection closed: re-arm the idle stop when it was the last one.
pub(crate) fn connection_closed(key: &LaunchKey) {
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    state.connected = state.connected.saturating_sub(1);
    if state.connected == 0 && state.run == RunState::Running {
        state.idle_deadline = state
            .spec
            .idle_timeout
            .map(|timeout| Instant::now() + timeout);
    }
    entry.changed.notify_all();
}

/// A request completed: restart the idle grace, since the process is quiet
/// only when no request is in flight either.
pub(crate) fn request_completed(key: &LaunchKey) {
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    if state.connected == 0 && state.run == RunState::Running {
        state.idle_deadline = state
            .spec
            .idle_timeout
            .map(|timeout| Instant::now() + timeout);
    }
    entry.changed.notify_all();
}

/// An environment is freed or dropped: re-arm the idle stop when nothing is
/// connected. The child keeps running.
pub(crate) fn release(key: &LaunchKey) {
    #[cfg(test)]
    {
        *lock(test_releases()).entry(key.clone()).or_insert(0) += 1;
    }
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    state
        .channels
        .retain(|registered| registered.strong_count() > 0);
    if state.connected == 0 && state.run == RunState::Running {
        state.idle_deadline = state
            .spec
            .idle_timeout
            .map(|timeout| Instant::now() + timeout);
    }
    entry.changed.notify_all();
}

/// The per-entry idle thread: close every channel and stop the child when the
/// grace period expires with no connected connection and no request in flight.
fn idle_loop(entry: &Weak<Entry>) {
    loop {
        let Some(entry) = entry.upgrade() else {
            return;
        };
        let mut state = entry.lock();
        if state.stopping
            || state.establishing > 0
            || state.run != RunState::Running
            || state.connected > 0
            || state.idle_deadline.is_none()
        {
            state = entry.wait(state);
            continue;
        }
        let Some(deadline) = state.idle_deadline else {
            state = entry.wait(state);
            continue;
        };
        let now = Instant::now();
        if now < deadline {
            state = entry.wait_timeout(state, deadline - now);
            continue;
        }
        let channels: Vec<Arc<dyn LauncherChannel>> =
            state.channels.iter().filter_map(Weak::upgrade).collect();
        // Fast path: a busy channel defers to its next completion. The claim
        // phase below is the authoritative check; this only avoids entering a
        // stop that is already known to be deferred.
        if !channels.iter().all(|channel| channel.is_idle()) {
            state = entry.wait(state);
            continue;
        }
        // Mark the entry stopping first: no new child spawns while the stop is
        // decided, and a concurrent acquire on an already-open channel is
        // resolved by the per-channel claim below. The deadline stays armed:
        // a deferred stop re-checks it after the completion notify.
        state.stopping = true;
        drop(state);

        // Claim every channel before closing any. A busy channel defers the
        // whole stop to its next completion, so a request that acquired a
        // channel between the deadline and the claim is never torn down.
        let mut claimed: Vec<Arc<dyn LauncherChannel>> = Vec::with_capacity(channels.len());
        let mut busy = false;
        for channel in &channels {
            if channel.claim_process_stop() {
                claimed.push(Arc::clone(channel));
            } else {
                busy = true;
                break;
            }
        }
        if busy {
            for channel in &claimed {
                channel.release_process_stop_claim();
            }
            entry.defer_stop();
            continue;
        }

        let child = {
            let mut state = entry.lock();
            state
                .channels
                .retain(|registered| registered.strong_count() > 0);
            state.last_port = state.port.take();
            state.material = None;
            state.child.take()
        };
        for channel in &claimed {
            channel.close_for_process_stop();
        }
        if let Some(mut running) = child {
            platform::terminate_child(&mut running.child);
            drop(running.stderr.finish());
        }

        let mut state = entry.lock();
        state.run = RunState::Gone;
        state.started_at = None;
        state.idle_deadline = None;
        state.stopping = false;
        entry.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    use crate::platform::security::long_temp_path;

    /// Generous bound for spawned-child startup and exit waits so slow CI
    /// hosts do not flake; not a production deadline.
    const SPAWNED_CHILD_TIMEOUT: Duration = Duration::from_secs(60);

    fn entry() -> Arc<Entry> {
        Arc::new(Entry::new(LaunchSpec {
            executable: PathBuf::from(r"C:\sidecar\mock.exe"),
            args: None,
            launch_timeout: None,
            idle_timeout: Some(Duration::from_millis(50)),
            sha256: None,
        }))
    }

    #[test]
    fn launch_token_is_base64url_without_padding() {
        const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        const LAST_CHARS: [char; 16] = [
            'A', 'E', 'I', 'M', 'Q', 'U', 'Y', 'c', 'g', 'k', 'o', 's', 'w', '0', '4', '8',
        ];
        for _ in 0..256 {
            let material = LaunchMaterial::mint().expect("mint");
            let token = material.token().expose();
            assert_eq!(token.len(), 43, "{token}");
            assert!(!token.contains('='), "{token}");
            assert!(
                token.chars().all(|character| ALPHABET.contains(character)),
                "{token}"
            );
            let last = token.chars().last().expect("a token is non-empty");
            assert!(LAST_CHARS.contains(&last), "{token}");
        }
    }

    #[test]
    fn launch_rechecks_the_path_dacl_at_spawn() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("sidecar.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(crate::platform::security::set_test_dacl(
            &path,
            "D:P(A;;FA;;;OW)"
        ));
        crate::config::recheck_launch_path(&path, None).expect("initial check accepts the path");
        assert!(crate::platform::security::set_test_dacl(
            &path,
            "D:P(A;;FA;;;OW)(A;;FA;;;WD)"
        ));
        let spec = LaunchSpec {
            executable: path,
            args: None,
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        };
        let error = spawn(&spec, 0)
            .err()
            .expect("spawn refuses the changed DACL");
        assert!(
            matches!(
                error,
                SidecarError::Config(ConfigError::InvalidLaunchPath { reason, .. })
                    if reason == "the file grants write access to another principal"
            ),
            "{error}"
        );
    }

    #[test]
    fn spawn_rechecks_the_sha256_pin_at_spawn() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = launchable_cmd(temp.path());
        let digest = crate::platform::file_sha256(&path).expect("hash the executable");
        {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .expect("open the executable for append");
            file.write_all(b"tampered").expect("modify the executable");
        }
        let marker = temp.path().join("spawned.txt");
        let spec = LaunchSpec {
            executable: path,
            args: Some(format!("/c echo spawned > \"{}\"", marker.display())),
            launch_timeout: None,
            idle_timeout: None,
            sha256: Some(digest),
        };
        let error = spawn(&spec, 0)
            .err()
            .expect("spawn refuses the changed file");
        assert!(
            matches!(
                error,
                SidecarError::Config(ConfigError::InvalidLaunchPath { reason, .. })
                    if reason == "the file's SHA-256 does not match SidecarLaunchSha256"
            ),
            "{error}"
        );
        assert!(!marker.exists(), "no child process is created");
    }

    #[test]
    fn spawn_with_a_matching_sha256_pin_spawns() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = launchable_cmd(temp.path());
        let digest = crate::platform::file_sha256(&path).expect("hash the executable");
        let spec = LaunchSpec {
            executable: path,
            args: Some("/c \"ping -n 30 127.0.0.1 >nul & rem\"".to_owned()),
            launch_timeout: None,
            idle_timeout: None,
            sha256: Some(digest),
        };
        let (mut child, capture, _material) = spawn(&spec, 0).expect("a matching pin spawns");
        assert!(
            matches!(child.try_wait(), Ok(None)),
            "the child is running after the spawn"
        );
        platform::terminate_child(&mut child);
        drop(capture.finish());
    }

    #[test]
    fn spawn_holds_both_handles_and_runs_in_the_executable_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = launchable_cmd(temp.path());
        let marker = temp.path().join("cwd.txt");
        let spec = LaunchSpec {
            executable: path,
            args: Some(format!("/c cd > \"{}\" & rem", marker.display())),
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        };
        let (child, capture, _material) =
            spawn(&spec, 0).expect("spawn succeeds while both handles are held");
        let mut guard = ChildGuard::new(child);
        assert!(
            wait_for_child_exit(guard.child_mut(), SPAWNED_CHILD_TIMEOUT),
            "the spawned child exits within the bound"
        );
        drop(capture.finish());
        let reported = std::fs::read_to_string(&marker).expect("the child recorded its cwd");
        let reported = PathBuf::from(reported.trim());
        assert_eq!(
            std::fs::canonicalize(&reported).expect("canonical cwd"),
            std::fs::canonicalize(temp.path()).expect("canonical executable directory"),
            "the child's current directory is the executable's directory"
        );
    }

    #[test]
    fn spawn_refuses_a_changed_parent_dacl() {
        let temp = tempfile::tempdir().expect("tempdir");
        let parent = long_temp_path(temp.path()).join("app");
        std::fs::create_dir(&parent).expect("create the parent");
        let path = parent.join("cmd.exe");
        std::fs::copy(cmd(), &path).expect("copy cmd.exe");
        assert!(crate::platform::security::set_test_dacl(
            &path,
            "D:P(A;;FA;;;OW)"
        ));
        crate::config::recheck_launch_path(&path, None).expect("initial check accepts the tree");
        assert!(crate::platform::security::set_test_dacl(
            &parent,
            "D:P(A;;FA;;;OW)(A;;FA;;;WD)"
        ));
        let spec = LaunchSpec {
            executable: path,
            args: Some("/c rem".to_owned()),
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        };
        let error = spawn(&spec, 0)
            .err()
            .expect("spawn refuses the changed parent DACL");
        assert!(
            matches!(
                error,
                SidecarError::Config(ConfigError::InvalidLaunchPath { reason, .. })
                    if reason == "the directory grants write access to another principal"
            ),
            "{error}"
        );
    }

    #[test]
    fn the_guard_denies_renaming_or_deleting_the_executable_and_renaming_its_parent() {
        let temp = tempfile::tempdir().expect("tempdir");
        let parent = long_temp_path(temp.path()).join("app");
        std::fs::create_dir(&parent).expect("create the parent");
        let path = parent.join("sidecar.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(crate::platform::security::set_test_dacl(
            &path,
            "D:P(A;;FA;;;OW)"
        ));
        let guard = crate::config::recheck_launch_path(&path, None).expect("accepted path");
        let moved = parent.join("moved.exe");
        assert!(
            std::fs::rename(&path, &moved).is_err(),
            "the held executable handle denies rename"
        );
        assert!(
            std::fs::remove_file(&path).is_err(),
            "the held executable handle denies delete"
        );
        let moved_parent = temp.path().join("app-moved");
        assert!(
            std::fs::rename(&parent, &moved_parent).is_err(),
            "the held immediate-parent handle denies rename"
        );
        drop(guard);
        std::fs::rename(&path, &moved).expect("rename succeeds once the guard is dropped");
    }

    #[test]
    fn launch_spec_from_plan_carries_the_sha256_pin() {
        let plan = LaunchPlan {
            key: LaunchKey {
                driver: "pin".to_owned(),
            },
            executable: PathBuf::from(r"C:\sidecar\mock.exe"),
            args: None,
            launch_timeout: None,
            idle_timeout: None,
            sha256: Some([9_u8; 32]),
        };
        let spec = LaunchSpec::from_plan(&plan);
        assert_eq!(spec.sha256, Some([9_u8; 32]));

        let plan = LaunchPlan {
            sha256: None,
            ..plan
        };
        assert_eq!(LaunchSpec::from_plan(&plan).sha256, None);
    }

    #[test]
    fn launch_token_encoding_zeroizes_the_entropy_buffer() {
        let mut bytes = [0xAB_u8; 32];
        let token = encode_token(&mut bytes);
        assert_eq!(token.len(), 43);
        assert_eq!(bytes, [0_u8; 32]);
    }

    #[test]
    fn starting_the_idle_thread_pins_the_module_first() {
        let entry = entry();
        entry.start_idle_thread();
        assert!(
            crate::platform::pinned_sites() & (1 << crate::platform::PinSite::Launcher as u32) != 0,
            "start_idle_thread pins the module before spawning the idle thread"
        );
    }

    #[test]
    fn defer_stop_keeps_the_rearmed_idle_deadline() {
        let entry = entry();
        let rearmed = Instant::now() + Duration::from_secs(30);
        {
            let mut state = entry.lock();
            state.run = RunState::Running;
            state.stopping = true;
            state.idle_deadline = Some(rearmed);
        }

        entry.defer_stop();

        let state = entry.lock();
        assert!(!state.stopping, "the stop decision is undone");
        assert_eq!(
            state.idle_deadline,
            Some(rearmed),
            "a completion's re-armed deadline survives the busy deferral"
        );
    }

    #[test]
    fn defer_stop_keeps_an_expired_deadline_armed() {
        let entry = entry();
        let expired = Instant::now() - Duration::from_secs(1);
        {
            let mut state = entry.lock();
            state.run = RunState::Running;
            state.stopping = true;
            state.idle_deadline = Some(expired);
        }

        entry.defer_stop();

        let state = entry.lock();
        assert_eq!(
            state.idle_deadline,
            Some(expired),
            "the loop re-checks the expired deadline instead of losing the stop"
        );
    }

    struct FakeChannel {
        idle: AtomicBool,
        claimable: AtomicBool,
        is_idle_calls: AtomicUsize,
        claims: AtomicUsize,
        releases: AtomicUsize,
        closes: AtomicUsize,
    }

    impl FakeChannel {
        fn new(idle: bool, claimable: bool) -> Self {
            Self {
                idle: AtomicBool::new(idle),
                claimable: AtomicBool::new(claimable),
                is_idle_calls: AtomicUsize::new(0),
                claims: AtomicUsize::new(0),
                releases: AtomicUsize::new(0),
                closes: AtomicUsize::new(0),
            }
        }

        fn count(counter: &AtomicUsize) -> usize {
            counter.load(Ordering::SeqCst)
        }
    }

    impl LauncherChannel for FakeChannel {
        fn is_idle(&self) -> bool {
            self.is_idle_calls.fetch_add(1, Ordering::SeqCst);
            self.idle.load(Ordering::SeqCst)
        }

        fn claim_process_stop(&self) -> bool {
            self.claims.fetch_add(1, Ordering::SeqCst);
            self.claimable.load(Ordering::SeqCst)
        }

        fn release_process_stop_claim(&self) {
            self.releases.fetch_add(1, Ordering::SeqCst);
        }

        fn close_for_process_stop(&self) {
            self.closes.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// An entry with a due idle stop and `channel` registered.
    fn due_entry(channel: &Arc<dyn LauncherChannel>) -> (Arc<Entry>, Instant) {
        let entry = entry();
        let deadline = Instant::now() - Duration::from_secs(1);
        {
            let mut state = entry.lock();
            state.run = RunState::Running;
            state.idle_deadline = Some(deadline);
            state.channels.push(Arc::downgrade(channel));
        }
        (entry, deadline)
    }

    fn start_idle_loop(entry: &Arc<Entry>) {
        let weak = Arc::downgrade(entry);
        let _ = std::thread::spawn(move || idle_loop(&weak));
    }

    fn wait_until(what: &str, ready: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn idle_stop_claims_and_closes_an_idle_channel() {
        let fake = Arc::new(FakeChannel::new(true, true));
        let channel: Arc<dyn LauncherChannel> = fake.clone();
        let (entry, _) = due_entry(&channel);

        start_idle_loop(&entry);

        let deadline = Instant::now() + Duration::from_secs(5);
        let state = {
            let mut observed = entry.lock();
            while observed.run != RunState::Gone {
                assert!(Instant::now() < deadline, "the idle stop did not finish");
                observed = entry.wait_timeout(observed, Duration::from_millis(50));
            }
            observed
        };
        assert_eq!(FakeChannel::count(&fake.is_idle_calls), 1);
        assert_eq!(FakeChannel::count(&fake.claims), 1);
        assert_eq!(FakeChannel::count(&fake.releases), 0);
        assert_eq!(FakeChannel::count(&fake.closes), 1);
        assert!(!state.stopping);
        assert!(state.idle_deadline.is_none());
    }

    #[test]
    fn idle_stop_defers_when_a_channel_reports_busy() {
        let fake = Arc::new(FakeChannel::new(false, true));
        let channel: Arc<dyn LauncherChannel> = fake.clone();
        let (entry, deadline) = due_entry(&channel);

        start_idle_loop(&entry);

        wait_until("the busy check", || {
            FakeChannel::count(&fake.is_idle_calls) > 0
        });
        let state = entry.lock();
        assert_eq!(FakeChannel::count(&fake.claims), 0);
        assert_eq!(FakeChannel::count(&fake.releases), 0);
        assert_eq!(FakeChannel::count(&fake.closes), 0);
        assert_eq!(state.run, RunState::Running);
        assert!(!state.stopping);
        assert_eq!(state.idle_deadline, Some(deadline));
    }

    #[test]
    fn idle_stop_releases_the_claim_and_defers_when_a_channel_is_not_claimable() {
        let first = Arc::new(FakeChannel::new(true, true));
        let busy = Arc::new(FakeChannel::new(true, false));
        let first_trait: Arc<dyn LauncherChannel> = first.clone();
        let busy_trait: Arc<dyn LauncherChannel> = busy.clone();
        let (entry, _) = due_entry(&first_trait);
        entry.lock().channels.push(Arc::downgrade(&busy_trait));

        start_idle_loop(&entry);

        wait_until("the busy claim", || FakeChannel::count(&busy.claims) > 0);
        // Stop the retry loop from spinning on the still-expired deadline, as a
        // concurrent completion would re-arm it.
        let rearmed = Instant::now() + Duration::from_secs(30);
        entry.lock().idle_deadline = Some(rearmed);
        wait_until("the deferred stop", || !entry.lock().stopping);

        let state = entry.lock();
        assert!(FakeChannel::count(&first.claims) >= 1);
        assert!(FakeChannel::count(&first.releases) >= 1);
        assert_eq!(FakeChannel::count(&first.closes), 0);
        assert!(FakeChannel::count(&busy.claims) >= 1);
        assert_eq!(FakeChannel::count(&busy.releases), 0);
        assert_eq!(FakeChannel::count(&busy.closes), 0);
        assert_eq!(state.run, RunState::Running);
        assert!(!state.stopping);
        assert_eq!(state.idle_deadline, Some(rearmed));
    }

    #[test]
    fn establishing_guard_defers_idle_stop_then_rearms_and_stops_after_timeout() {
        let idle_timeout = Duration::from_millis(100);
        let launch = LaunchPlan {
            key: LaunchKey {
                driver: format!("establishing-idle-defer-{}", std::process::id()),
            },
            executable: PathBuf::from(r"C:\sidecar\mock.exe"),
            args: None,
            launch_timeout: None,
            idle_timeout: Some(idle_timeout),
            sha256: None,
        };
        let guard = establishing(&launch);
        let entry = lookup(&launch.key).expect("the establishing guard creates the entry");
        let fake = Arc::new(FakeChannel::new(true, true));
        let channel: Arc<dyn LauncherChannel> = fake.clone();
        let expired = Instant::now() - Duration::from_secs(1);
        {
            let mut state = entry.lock();
            state.run = RunState::Running;
            state.connected = 0;
            state.idle_deadline = Some(expired);
            state.channels.push(Arc::downgrade(&channel));
        }

        start_idle_loop(&entry);
        // Bounded wait longer than the expired grace: the guard keeps the stop
        // off even though the deadline is already due and nothing is connected.
        std::thread::sleep(idle_timeout * 3);
        {
            let state = entry.lock();
            assert_eq!(state.establishing, 1);
            assert_eq!(
                state.run,
                RunState::Running,
                "the child stays up while establishing"
            );
            assert_eq!(
                state.idle_deadline,
                Some(expired),
                "the expired deadline is not consumed"
            );
            assert!(!state.stopping);
        }
        assert_eq!(FakeChannel::count(&fake.claims), 0);
        assert_eq!(FakeChannel::count(&fake.closes), 0);

        let released_at = Instant::now();
        drop(guard);
        {
            let state = entry.lock();
            assert_eq!(state.establishing, 0, "release decrements the count");
            let rearmed = state.idle_deadline.expect("release re-arms the deadline");
            assert!(rearmed > expired, "release replaces the expired deadline");
            assert!(
                rearmed >= released_at + idle_timeout / 2,
                "release re-arms from the idle timeout"
            );
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        let state = {
            let mut state = entry.lock();
            while state.run != RunState::Gone {
                assert!(
                    Instant::now() < deadline,
                    "the idle stop runs after the guard releases"
                );
                state = entry.wait_timeout(state, Duration::from_millis(50));
            }
            state
        };
        let elapsed = released_at.elapsed();
        assert!(
            elapsed >= idle_timeout - Duration::from_millis(20),
            "the stop waits for the re-armed grace: {elapsed:?}"
        );
        assert_eq!(FakeChannel::count(&fake.claims), 1);
        assert_eq!(FakeChannel::count(&fake.closes), 1);
        assert!(state.idle_deadline.is_none());
        assert!(!state.stopping);
    }

    #[test]
    fn establishing_release_rearms_the_idle_deadline_only_on_the_last_guard() {
        let idle_timeout = Duration::from_millis(50);
        let launch = LaunchPlan {
            key: LaunchKey {
                driver: format!("establishing-release-{}", std::process::id()),
            },
            executable: PathBuf::from(r"C:\sidecar\mock.exe"),
            args: None,
            launch_timeout: None,
            idle_timeout: Some(idle_timeout),
            sha256: None,
        };
        let first = establishing(&launch);
        let entry = lookup(&launch.key).expect("the establishing guard creates the entry");
        let expired = Instant::now() - Duration::from_secs(1);
        {
            let mut state = entry.lock();
            state.run = RunState::Running;
            state.connected = 0;
            state.idle_deadline = Some(expired);
        }
        let second = establishing(&launch);
        assert_eq!(entry.lock().establishing, 2);

        drop(first);
        {
            let state = entry.lock();
            assert_eq!(state.establishing, 1);
            assert_eq!(
                state.idle_deadline,
                Some(expired),
                "a non-last release leaves the deadline alone"
            );
        }

        let released_at = Instant::now();
        drop(second);
        let state = entry.lock();
        assert_eq!(state.establishing, 0);
        let rearmed = state
            .idle_deadline
            .expect("the last release re-arms the deadline");
        assert!(rearmed > expired, "release replaces the expired deadline");
        assert!(
            rearmed >= released_at + idle_timeout / 2,
            "release re-arms from the idle timeout"
        );
    }

    fn cmd() -> PathBuf {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("System32")
            .join("cmd.exe")
    }

    /// Copy `cmd.exe` into `dir` so the test executable inherits the user-owned
    /// directory's DACL instead of System32's (writable by TrustedInstaller,
    /// which the launch check now accepts, and under system ancestors).
    fn launchable_cmd(dir: &std::path::Path) -> PathBuf {
        let dir = long_temp_path(dir);
        let target = dir.join("cmd.exe");
        std::fs::copy(cmd(), &target).expect("copy cmd.exe");
        target
    }

    fn plan(
        executable: PathBuf,
        driver: &str,
        args: String,
        launch_timeout: Option<Duration>,
    ) -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 0,
            server_name: "127.0.0.1".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: Some(LaunchPlan {
                key: LaunchKey {
                    driver: driver.to_owned(),
                },
                executable,
                args: Some(args),
                launch_timeout,
                idle_timeout: None,
                sha256: None,
            }),
        }
    }

    fn log_lines(path: &std::path::Path) -> Vec<String> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn wait_for_lines(path: &std::path::Path, count: usize, timeout: Duration) -> Vec<String> {
        let deadline = Instant::now() + timeout;
        loop {
            let lines = log_lines(path);
            if lines.len() >= count {
                return lines;
            }
            assert!(Instant::now() < deadline, "the child did not log in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn choose_loopback_port_returns_a_bindable_loopback_port() {
        let port = choose_loopback_port(&[]).expect("a loopback port");
        assert!(
            std::net::TcpListener::bind(("127.0.0.1", port)).is_ok(),
            "the chosen port is bindable"
        );
    }

    #[test]
    fn launch_args_append_the_host_bind_and_material_flag() {
        assert_eq!(
            launch_args(None, 4567),
            "--bind 127.0.0.1:4567 --launch-material-stdin"
        );
        assert_eq!(
            launch_args(Some("   "), 4567),
            "--bind 127.0.0.1:4567 --launch-material-stdin"
        );
        assert_eq!(
            launch_args(Some("--flag \"a b\""), 4567),
            "--flag \"a b\" --bind 127.0.0.1:4567 --launch-material-stdin"
        );
    }

    /// The port the host appended to a child's command line, read back from
    /// the `%CMDCMDLINE%` line the child logged.
    fn logged_port(line: &str) -> u16 {
        let marker = "--bind 127.0.0.1:";
        let start = line
            .find(marker)
            .unwrap_or_else(|| panic!("the host appended --bind: {line:?}"))
            + marker.len();
        let digits: String = line[start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().expect("a decimal port")
    }

    /// Keep the readiness dial hermetic: a valid injected root means the
    /// connect path never depends on the machine's system store.
    fn test_roots() -> crate::ipc::trust_roots::TrustRootsGuard {
        let identity = crate::test_certs::TlsIdentity::generate();
        crate::ipc::trust_roots::TrustRootsGuard::install(identity.server_cert.as_bytes())
            .expect("install the test trust root")
    }

    /// Kill and reap a spawned child when a test exits or panics.
    struct ChildGuard(Option<Child>);

    impl ChildGuard {
        fn new(child: Child) -> Self {
            Self(Some(child))
        }

        fn child_mut(&mut self) -> &mut Child {
            self.0.as_mut().expect("the guarded child is present")
        }
    }

    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                platform::terminate_child(&mut child);
            }
        }
    }

    /// Kill and reap an entry's child when a test exits or panics.
    struct EntryChildGuard(Arc<Entry>);

    impl Drop for EntryChildGuard {
        fn drop(&mut self) {
            let running = { self.0.lock().child.take() };
            if let Some(mut running) = running {
                platform::terminate_child(&mut running.child);
                drop(running.stderr.finish());
            }
        }
    }

    /// Wait for `child` to exit, at most `timeout`, polling every 20 ms.
    fn wait_for_child_exit(child: &mut Child, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A shared in-memory sink for the capture's mirror thread.
    #[derive(Clone, Default)]
    struct SharedSink(Arc<Mutex<Vec<u8>>>);

    impl SharedSink {
        fn bytes(&self) -> Vec<u8> {
            self.0.lock_recover().clone()
        }
    }

    impl Write for SharedSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock_recover().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A gate that blocks the mirror thread until the test releases it.
    struct BlockingGate {
        released: Mutex<bool>,
        condvar: Condvar,
    }

    impl BlockingGate {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                released: Mutex::new(false),
                condvar: Condvar::new(),
            })
        }

        fn wait(&self) {
            let mut released = self.released.lock_recover();
            while !*released {
                released = self.condvar.wait_recover(released);
            }
        }

        fn release(&self) {
            *self.released.lock_recover() = true;
            self.condvar.notify_all();
        }
    }

    /// Release the blocking gate even when a test panics.
    struct GateRelease(Arc<BlockingGate>);

    impl Drop for GateRelease {
        fn drop(&mut self) {
            self.0.release();
        }
    }

    /// A mirror sink that blocks on its first write until the gate releases.
    struct BlockingSink {
        gate: Arc<BlockingGate>,
        bytes: SharedSink,
    }

    impl Write for BlockingSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.gate.wait();
            self.bytes.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn lost_port_retries_three_distinct_ports_then_fails() {
        let _roots = test_roots();
        let temp = tempfile::tempdir().expect("tempdir");
        let log = temp.path().join("ports.txt");
        // The child lives past the stdin write and then exits, so every attempt
        // fails as an early exit rather than as a stdin-write defect. `rem`
        // swallows the host-appended arguments so `ping` keeps its own. The
        // `/c` command is quoted so cmd.exe keeps the appended arguments in
        // `%CMDCMDLINE%` instead of truncating it at the redirection.
        let args = format!(
            "/c \"echo %CMDCMDLINE% >> \"{}\" & ping -n 2 127.0.0.1 >nul & rem\"",
            log.display()
        );
        let plan = plan(
            launchable_cmd(temp.path()),
            "lost_port_retries_three_distinct_ports_then_fails",
            args,
            Some(Duration::from_secs(10)),
        );
        let error = match acquire(&plan) {
            Ok(_) => panic!("every child exits before it is ready"),
            Err(error) => error,
        };
        assert!(matches!(error, SidecarError::Launch(_)), "{error}");

        let lines = wait_for_lines(&log, 3, SPAWNED_CHILD_TIMEOUT);
        assert_eq!(lines.len(), 3, "exactly three spawn attempts");
        let ports: Vec<u16> = lines.iter().map(|line| logged_port(line)).collect();
        assert!(
            lines
                .iter()
                .all(|line| line.contains("--launch-material-stdin")),
            "every attempt passes the launch-material flag: {lines:?}"
        );
        assert!(!lines.iter().any(|line| line.contains("{port}")));
        assert_eq!(
            ports.iter().collect::<std::collections::HashSet<_>>().len(),
            3,
            "every attempt draws a distinct port: {ports:?}"
        );
    }

    #[test]
    fn readiness_deadline_expiry_does_not_respawn() {
        let _roots = test_roots();
        let temp = tempfile::tempdir().expect("tempdir");
        let log = temp.path().join("ports.txt");
        let args = format!(
            "/c \"echo %CMDCMDLINE% >> \"{}\" & ping -n 30 127.0.0.1 >nul & rem\"",
            log.display()
        );
        let plan = plan(
            launchable_cmd(temp.path()),
            "readiness_deadline_expiry_does_not_respawn",
            args,
            Some(Duration::from_millis(300)),
        );
        let started = Instant::now();
        let error = match acquire(&plan) {
            Ok(_) => panic!("the child never binds"),
            Err(error) => error,
        };
        let elapsed = started.elapsed();
        assert!(matches!(error, SidecarError::Launch(_)), "{error}");
        assert!(elapsed >= Duration::from_millis(300), "{elapsed:?}");
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");

        let lines = wait_for_lines(&log, 1, SPAWNED_CHILD_TIMEOUT);
        assert_eq!(lines.len(), 1, "one attempt, no respawn");
        // The live child that never bound is terminated and reaped.
        let entry = lookup(&LaunchKey {
            driver: "readiness_deadline_expiry_does_not_respawn".to_owned(),
        })
        .expect("the launcher entry");
        let state = entry.lock();
        assert!(state.child.is_none(), "the child is reaped");
        assert_eq!(state.run, RunState::Gone);
    }

    #[test]
    fn relaunch_chooses_a_new_port() {
        let temp = tempfile::tempdir().expect("tempdir");
        let log = temp.path().join("ports.txt");
        let args = format!(
            "/c \"echo %CMDCMDLINE% >> \"{}\" & ping -n 30 127.0.0.1 >nul & rem\"",
            log.display()
        );
        let entry = Arc::new(Entry::new(LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some(args),
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        }));

        let (ensured, first, material) = entry.ensure_running(&[]).expect("the first spawn");
        assert!(matches!(ensured, Ensured::Spawned));
        wait_for_lines(&log, 1, SPAWNED_CHILD_TIMEOUT);

        drop(entry.fail_launch(&material));
        let (ensured, second, material) = entry.ensure_running(&[]).expect("the relaunch");
        assert!(matches!(ensured, Ensured::Spawned));
        let lines = wait_for_lines(&log, 2, SPAWNED_CHILD_TIMEOUT);
        assert_eq!(lines.len(), 2);
        assert_eq!(logged_port(&lines[0]), first, "the child was told its port");
        assert_eq!(
            logged_port(&lines[1]),
            second,
            "the child was told its port"
        );
        assert_ne!(first, second, "a relaunch never reuses the stopped port");
        drop(entry.fail_launch(&material));
    }

    #[test]
    fn endpoint_accepts_uses_the_dial_port() {
        let listener =
            std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind a loopback listener");
        let port = listener.local_addr().expect("local address").port();
        let base = plan(
            cmd(),
            "endpoint_accepts_uses_the_dial_port",
            String::new(),
            None,
        );
        assert_eq!(base.port, 0);
        let dial = base.for_launch_dial(
            port,
            crate::secret::Secret::new("dial-token".to_owned()),
            crate::transport::LaunchPin::new([1_u8; 32]),
        );
        assert!(endpoint_accepts(&dial), "the dial clone names the listener");
        assert!(
            !endpoint_accepts(&base),
            "the placeholder port is not dialed"
        );
        drop(listener);
    }

    #[test]
    fn spawning_a_child_pins_the_module_without_an_idle_timeout() {
        let temp = tempfile::tempdir().expect("tempdir");
        let entry = Arc::new(Entry::new(LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some("/c \"ping -n 30 127.0.0.1 >nul & rem\"".to_owned()),
            launch_timeout: Some(Duration::from_secs(10)),
            idle_timeout: None,
            sha256: None,
        }));
        let _guard = EntryChildGuard(Arc::clone(&entry));

        let (ensured, _port, material) = entry.ensure_running(&[]).expect("spawn the child");
        assert!(matches!(ensured, Ensured::Spawned));
        assert!(
            crate::platform::pinned_sites() & (1 << crate::platform::PinSite::Launcher as u32) != 0,
            "the spawned child pins the host module even without an idle timeout"
        );
        drop(entry.fail_launch(&material));
    }

    #[test]
    fn stderr_tail_keeps_the_newest_bytes() {
        let mut bytes = b"OLD-MARKER-".to_vec();
        bytes.extend(std::iter::repeat_n(b'a', 5000));
        bytes.extend_from_slice(b"-NEW-MARKER");
        let mut tail = StderrTail::new();
        tail.push(&bytes);
        let snapshot = tail.snapshot();
        assert_eq!(snapshot.len(), 4096);
        assert!(snapshot.starts_with('a'), "{snapshot:?}");
        assert!(snapshot.ends_with("-NEW-MARKER"), "{snapshot:?}");
        assert!(!snapshot.contains("OLD-MARKER"));

        let mut exact = StderrTail::new();
        exact.push(&[b'x'; 4096]);
        assert_eq!(exact.snapshot(), "x".repeat(4096));

        let mut over = StderrTail::new();
        let mut bytes = vec![b'y'; 4097];
        bytes[1..].fill(b'x');
        over.push(&bytes);
        assert_eq!(over.snapshot(), "x".repeat(4096));
    }

    #[test]
    fn stderr_tail_keeps_the_newest_twenty_lines() {
        let mut tail = StderrTail::new();
        let mut input = String::new();
        for line in 1..=25 {
            input.push_str(&format!("line-{line:02}\n"));
        }
        tail.push(input.as_bytes());
        let snapshot = tail.snapshot();
        let expected = (6..=25)
            .map(|line| format!("line-{line:02}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(snapshot, expected);
        assert_eq!(snapshot.matches('\n').count(), 19);
        assert!(!snapshot.contains("line-05"));
        assert!(!snapshot.contains("line-01"));

        let mut tail = StderrTail::new();
        tail.push(b"one\ntwo\n");
        assert_eq!(tail.snapshot(), "one\ntwo");

        let mut tail = StderrTail::new();
        tail.push(b"a\n\n");
        let snapshot = tail.snapshot();
        assert_eq!(snapshot, "a", "trailing empty lines are dropped");
        assert_eq!(tail.snapshot(), snapshot, "snapshot is idempotent");
        let mut again = StderrTail::new();
        again.push(snapshot.as_bytes());
        assert_eq!(again.snapshot(), snapshot, "snapshot is idempotent");

        let tail = StderrTail::new();
        assert_eq!(tail.snapshot(), "");
    }

    #[test]
    fn stderr_tail_strips_control_characters() {
        let mut tail = StderrTail::new();
        tail.push(b"a\x00b\x07c\x1bd\x08e\x7ff\r\ng\th\x1b[31m");
        tail.push(&[0xff, 0xfe]);
        tail.push("\u{85}".as_bytes());
        assert_eq!(tail.snapshot(), "abcdef\ng\th[31m\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn stderr_tail_bound_holds_after_lossy_decoding() {
        let mut tail = StderrTail::new();
        tail.push(&[0xff; 4096]);
        let snapshot = tail.snapshot();
        assert_eq!(snapshot.len(), 4095);
        assert_eq!(snapshot.chars().count(), 1365);
        assert!(snapshot.chars().all(|character| character == '\u{FFFD}'));
        assert!(snapshot.len() <= 4096);
    }

    #[test]
    fn stderr_redactor_redacts_the_minted_token_across_chunks() {
        let material = LaunchMaterial::mint().expect("mint the material");
        let token = material.token().expose();
        let prefix = &token[..10];
        let pieces = [&token[..10], &token[10..25], &token[25..]];
        let mut redactor = StderrRedactor::new(token.as_bytes());
        let mut out = Vec::new();
        redactor.push(b"before ", &mut out);
        for piece in pieces {
            redactor.push(piece.as_bytes(), &mut out);
        }
        redactor.push(b" after ", &mut out);
        redactor.push(prefix.as_bytes(), &mut out);
        redactor.push(b"!", &mut out);
        redactor.finish(&mut out);
        let text = String::from_utf8(out).expect("the redacted output is UTF-8");
        assert_eq!(text, format!("before [redacted-token] after {prefix}!"));
        assert_eq!(text.matches(REDACTED_TOKEN).count(), 1);
        assert!(!text.contains(token));

        let mut redactor = StderrRedactor::new(token.as_bytes());
        let mut out = Vec::new();
        redactor.push(format!("{token}{token}").as_bytes(), &mut out);
        redactor.finish(&mut out);
        let text = String::from_utf8(out).expect("the redacted output is UTF-8");
        assert_eq!(text, "[redacted-token][redacted-token]");
        assert!(!text.contains(token));
    }

    #[test]
    fn stderr_redactor_redacts_a_near_complete_token_prefix() {
        let material = LaunchMaterial::mint().expect("mint the material");
        let token = material.token().expose();
        let p = &token[..42];
        let p16 = &token[..16];
        let p15 = &token[..15];

        let redact = |chunks: &[&[u8]], finish: bool| {
            let mut redactor = StderrRedactor::new(token.as_bytes());
            let mut out = Vec::new();
            for chunk in chunks {
                redactor.push(chunk, &mut out);
            }
            if finish {
                redactor.finish(&mut out);
            }
            String::from_utf8(out).expect("the redacted output is UTF-8")
        };

        assert_eq!(redact(&[p.as_bytes(), b"\n"], false), "[redacted-token]\n");
        assert_eq!(redact(&[p.as_bytes()], true), "[redacted-token]");
        assert_eq!(redact(&[p16.as_bytes(), b"!"], false), "[redacted-token]!");
        assert_eq!(redact(&[p15.as_bytes(), b"!"], false), format!("{p15}!"));
        assert!(!redact(&[p.as_bytes(), b"\n"], false).contains(p));
        assert!(!redact(&[p.as_bytes()], true).contains(p));
        assert!(!redact(&[p16.as_bytes(), b"!"], false).contains(p));
    }

    #[test]
    fn stderr_redactor_redacts_pem_blocks_across_chunks() {
        let material = LaunchMaterial::mint().expect("mint the material");
        let token = material.token().expose().to_owned();
        let framed = material.frame();
        let mut redactor = StderrRedactor::new(token.as_bytes());
        let mut out = Vec::new();
        for chunk in framed.expose().chunks(7) {
            redactor.push(chunk, &mut out);
        }
        redactor.finish(&mut out);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert_eq!(text.matches(REDACTED_PEM).count(), 2, "{text}");
        assert_eq!(text.matches(REDACTED_TOKEN).count(), 1, "{text}");
        let cert = String::from_utf8_lossy(material.cert_pem().expose()).into_owned();
        let key = String::from_utf8_lossy(material.key_pem().expose()).into_owned();
        for forbidden in [
            "-----BEGIN",
            "-----END",
            "CERTIFICATE",
            "PRIVATE KEY",
            cert.as_str(),
            key.as_str(),
            token.as_str(),
        ] {
            assert!(!text.contains(forbidden), "leaked {forbidden:?}");
        }

        let mut redactor = StderrRedactor::new(token.as_bytes());
        let mut out = Vec::new();
        redactor.push(b"before -----BEGIN PRIVATE KEY-----\nkeybytes", &mut out);
        redactor.finish(&mut out);
        assert_eq!(String::from_utf8_lossy(&out), "before [redacted-pem]");

        let mut redactor = StderrRedactor::new(token.as_bytes());
        let mut out = Vec::new();
        redactor.push(b"-----BEGINNING text", &mut out);
        redactor.finish(&mut out);
        assert_eq!(String::from_utf8_lossy(&out), "-----BEGINNING text");
    }

    #[test]
    fn stderr_capture_redacts_the_minted_token_in_tail_and_mirror() {
        let temp = tempfile::tempdir().expect("tempdir");
        let executable = launchable_cmd(temp.path());
        let args = r#"/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & exit /b 7"#;
        let platform::SpawnedChild {
            child,
            mut stdin,
            stderr,
        } = platform::spawn_child(&executable, Some(args)).expect("spawn cmd");
        let mut guard = ChildGuard::new(child);
        let material = LaunchMaterial::mint().expect("mint the material");
        let token = material.token().expose().to_owned();
        let sink = SharedSink::default();
        let capture =
            StderrCapture::start_with_mirror(stderr, token.as_bytes(), Box::new(sink.clone()))
                .expect("capture starts");
        let framed = material.frame();
        stdin
            .write_all(framed.expose())
            .expect("write the launch material");
        drop(stdin);
        assert!(
            wait_for_child_exit(guard.child_mut(), SPAWNED_CHILD_TIMEOUT),
            "the echoing child exits"
        );
        let tail = capture.finish();

        let cert = String::from_utf8_lossy(material.cert_pem().expose()).into_owned();
        let key = String::from_utf8_lossy(material.key_pem().expose()).into_owned();
        let mirrored = String::from_utf8_lossy(&sink.bytes()).into_owned();
        for text in [tail.as_str(), mirrored.as_str()] {
            assert_eq!(text.matches(REDACTED_PEM).count(), 2, "{text}");
            for forbidden in [
                token.as_str(),
                "-----BEGIN",
                "-----END",
                "CERTIFICATE",
                "PRIVATE KEY",
                cert.as_str(),
                key.as_str(),
            ] {
                assert!(!text.contains(forbidden), "leaked {forbidden:?}");
            }
        }
        assert!(tail.contains(REDACTED_TOKEN));
        assert!(mirrored.contains(REDACTED_TOKEN));
    }

    #[test]
    fn stderr_mirror_queue_full_keeps_draining_the_tail() {
        let temp = tempfile::tempdir().expect("tempdir");
        let executable = launchable_cmd(temp.path());
        let line = "X".repeat(64);
        let args = format!(
            "/c (for /L %i in (1,1,2000) do @echo {line} 1>&2) & echo QUEUE_TAIL_MARKER 1>&2"
        );
        let platform::SpawnedChild {
            child,
            stdin,
            stderr,
        } = platform::spawn_child(&executable, Some(&args)).expect("spawn cmd");
        drop(stdin);
        let mut guard = ChildGuard::new(child);
        let gate = BlockingGate::new();
        let sink = SharedSink::default();
        let capture = StderrCapture::start_with_mirror(
            stderr,
            b"unused-token",
            Box::new(BlockingSink {
                gate: Arc::clone(&gate),
                bytes: sink.clone(),
            }),
        )
        .expect("capture starts");
        let _release = GateRelease(Arc::clone(&gate));

        assert!(
            wait_for_child_exit(guard.child_mut(), SPAWNED_CHILD_TIMEOUT),
            "the child finishes writing while the mirror is blocked"
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if capture.snapshot().contains("QUEUE_TAIL_MARKER") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the reader keeps draining into the tail while the mirror is blocked"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            sink.bytes().is_empty(),
            "the mirror is still blocked on its first write"
        );

        gate.release();
        let started = Instant::now();
        let tail = capture.finish();
        assert!(
            started.elapsed() < STDERR_DRAIN_TIMEOUT,
            "the released mirror drains promptly"
        );
        assert!(tail.contains("QUEUE_TAIL_MARKER"), "{tail:?}");
        assert!(
            !sink.bytes().is_empty(),
            "the mirror writes the queued chunks after release"
        );
    }

    #[test]
    fn stderr_finish_detaches_a_lingering_reader_at_the_bound() {
        let temp = tempfile::tempdir().expect("tempdir");
        let executable = launchable_cmd(temp.path());
        let done = temp.path().join("holder-done.txt");
        let script = format!(
            "Start-Sleep -Milliseconds 3000; Set-Content -Path '{}' -Value done",
            done.display()
        );
        let args = format!(
            r#"/c start /b powershell -NoProfile -NonInteractive -Command "{script}" & echo DETACH_MARKER 1>&2 & exit /b 7"#
        );
        let platform::SpawnedChild {
            child,
            stdin,
            stderr,
        } = platform::spawn_child(&executable, Some(&args)).expect("spawn cmd");
        drop(stdin);
        let mut guard = ChildGuard::new(child);
        let capture = StderrCapture::start_with_mirror(
            stderr,
            b"unused-token",
            Box::new(SharedSink::default()),
        )
        .expect("capture starts");

        let started = Instant::now();
        let tail = capture.finish();
        let elapsed = started.elapsed();
        assert!(tail.contains("DETACH_MARKER"), "{tail:?}");
        assert!(
            elapsed >= Duration::from_millis(1500),
            "finish waits for the descendant to close stderr until the bound: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(4),
            "finish detaches at the shared drain bound: {elapsed:?}"
        );

        let deadline = Instant::now() + SPAWNED_CHILD_TIMEOUT;
        while !done.exists() {
            assert!(Instant::now() < deadline, "the lingering holder exits");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            wait_for_child_exit(guard.child_mut(), SPAWNED_CHILD_TIMEOUT),
            "the parent cmd exits"
        );
    }

    #[test]
    fn failed_attempt_reports_exit_code_and_stderr_tail() {
        let temp = tempfile::tempdir().expect("tempdir");
        let spec = LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some("/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem".to_owned()),
            launch_timeout: Some(Duration::from_secs(10)),
            idle_timeout: None,
            sha256: None,
        };
        let entry = Arc::new(Entry::new(spec));
        let _guard = EntryChildGuard(Arc::clone(&entry));
        let (ensured, _port, material) = entry.ensure_running(&[]).expect("spawn the child");
        assert!(matches!(ensured, Ensured::Spawned));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !entry.child_has_exited() {
            assert!(Instant::now() < deadline, "the child did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
        let failure = entry
            .fail_launch(&material)
            .expect("the attempt matches the spawned child");
        assert_eq!(failure.exit_code, Some(7));
        assert!(failure.tail.contains("UNIT_MARKER"), "{}", failure.tail);
        assert!(!failure.tail.contains(material.token().expose()));
        let state = entry.lock();
        assert_eq!(state.run, RunState::Gone);
        assert!(state.child.is_none());
    }

    #[test]
    fn deadline_reports_a_child_that_exited_at_the_deadline() {
        let temp = tempfile::tempdir().expect("tempdir");
        let spec = LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some("/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem".to_owned()),
            launch_timeout: Some(Duration::from_secs(10)),
            idle_timeout: None,
            sha256: None,
        };
        let entry = Arc::new(Entry::new(spec));
        let _guard = EntryChildGuard(Arc::clone(&entry));
        let (ensured, _port, material) = entry.ensure_running(&[]).expect("spawn the child");
        assert!(matches!(ensured, Ensured::Spawned));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !entry.child_has_exited() {
            assert!(Instant::now() < deadline, "the child did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
        let failure = match entry.deadline_failure(&material) {
            DialFailure::ChildExited(failure) => failure,
            _ => panic!("an exited child at the deadline is ChildExited"),
        };
        assert!(
            entry.fail_launch(&material).is_none(),
            "the deadline path consumed the child and acquire uses the carried diagnostic"
        );
        assert!(failure.exited);
        assert_eq!(failure.exit_code, Some(7));
        assert!(failure.tail.contains("UNIT_MARKER"), "{}", failure.tail);
        assert!(
            !failure.tail.contains(material.token().expose()),
            "the diagnostic never carries the token"
        );
        let state = entry.lock();
        assert_eq!(state.run, RunState::Gone);
        assert!(state.child.is_none());
    }

    #[test]
    fn deadline_returns_deadline_and_terminates_a_live_child() {
        let temp = tempfile::tempdir().expect("tempdir");
        let spec = LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some("/c \"ping -n 30 127.0.0.1 >nul & rem\"".to_owned()),
            launch_timeout: Some(Duration::from_secs(10)),
            idle_timeout: None,
            sha256: None,
        };
        let entry = Arc::new(Entry::new(spec));
        let _guard = EntryChildGuard(Arc::clone(&entry));
        let (ensured, _port, material) = entry.ensure_running(&[]).expect("spawn the child");
        assert!(matches!(ensured, Ensured::Spawned));
        assert!(
            matches!(entry.deadline_failure(&material), DialFailure::Deadline),
            "a live child at the deadline is Deadline"
        );
        let state = entry.lock();
        assert_eq!(state.run, RunState::Gone);
        assert!(state.child.is_none(), "the live child was reaped");
    }

    #[test]
    fn stale_fail_launch_leaves_a_replacement_child_running() {
        let temp = tempfile::tempdir().expect("tempdir");
        let entry = Arc::new(Entry::new(LaunchSpec {
            executable: launchable_cmd(temp.path()),
            args: Some("/c \"ping -n 30 127.0.0.1 >nul & rem\"".to_owned()),
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        }));
        let _guard = EntryChildGuard(Arc::clone(&entry));
        let (ensured, port_a, material_a) = entry.ensure_running(&[]).expect("the first spawn");
        assert!(matches!(ensured, Ensured::Spawned));

        let mut attempt_a = {
            let mut state = entry.lock();
            state.child.take().expect("the first child is installed")
        };
        platform::terminate_child(&mut attempt_a.child);
        drop(attempt_a.stderr.finish());

        let spec = entry.lock().spec.clone();
        let port_b = choose_loopback_port(&[port_a]).expect("a replacement port");
        let (child_b, capture_b, material_b) = spawn(&spec, port_b).expect("spawn replacement");
        {
            let mut state = entry.lock();
            state.child = Some(RunningChild {
                child: child_b,
                stderr: capture_b,
            });
            state.run = RunState::Running;
            state.port = Some(port_b);
            state.material = Some(Arc::clone(&material_b));
            state.started_at = Some(Instant::now());
            state.idle_deadline = None;
        }

        assert!(
            entry.fail_launch(&material_a).is_none(),
            "a stale attempt does not touch the replacement"
        );
        {
            let mut state = entry.lock();
            assert_eq!(state.run, RunState::Running);
            let running = state.child.as_mut().expect("the replacement is kept");
            assert!(
                matches!(running.child.try_wait(), Ok(None)),
                "the replacement child is still running"
            );
            assert!(Arc::ptr_eq(
                state.material.as_ref().expect("the replacement material"),
                &material_b
            ));
        }

        let failure = entry
            .fail_launch(&material_b)
            .expect("the replacement attempt matches");
        assert_eq!(failure.exit_code, None);
        let state = entry.lock();
        assert_eq!(state.run, RunState::Gone);
        assert!(state.child.is_none());
    }

    #[test]
    fn stdin_write_failure_classifies_an_exited_child_as_early_exit() {
        let temp = tempfile::tempdir().expect("tempdir");
        let executable = launchable_cmd(temp.path());
        let platform::SpawnedChild {
            child,
            stdin,
            stderr,
        } = platform::spawn_child(&executable, Some("/c exit /b 7")).expect("spawn cmd");
        drop(stdin);
        drop(stderr);
        let mut guard = ChildGuard::new(child);
        assert!(
            wait_for_child_exit(guard.child_mut(), SPAWNED_CHILD_TIMEOUT),
            "the child exits"
        );
        assert_eq!(
            classify_stdin_write_failure(guard.child_mut()),
            StdinWriteFailure::ChildExited { exit_code: Some(7) }
        );
        assert_eq!(
            platform::child_exit_code(guard.child_mut()),
            Some(7),
            "the observed exit code survives classification"
        );

        let platform::SpawnedChild {
            child,
            stdin,
            stderr,
        } = platform::spawn_child(&executable, Some("/c \"ping -n 30 127.0.0.1 >nul & rem\""))
            .expect("spawn cmd");
        drop(stdin);
        drop(stderr);
        let mut guard = ChildGuard::new(child);
        assert_eq!(
            classify_stdin_write_failure(guard.child_mut()),
            StdinWriteFailure::MaterialDefect,
            "a live child is a material write defect"
        );
    }

    #[test]
    fn acquire_exhausted_attempts_reports_exit_code_and_marker() {
        let _roots = test_roots();
        let temp = tempfile::tempdir().expect("tempdir");
        let plan = plan(
            launchable_cmd(temp.path()),
            "acquire_exhausted_attempts_reports_exit_code_and_marker",
            "/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem".to_owned(),
            Some(Duration::from_secs(10)),
        );
        let started = Instant::now();
        let error = match acquire(&plan) {
            Ok(_) => panic!("every child exits before it is ready"),
            Err(error) => error,
        };
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
        match &error {
            SidecarError::Launch(LaunchError::NotReady {
                attempts,
                exit_code,
                tail,
            }) => {
                assert_eq!(*attempts, 3);
                assert_eq!(*exit_code, Some(7));
                assert!(tail.contains("UNIT_MARKER"), "{tail}");
                assert!(tail.len() <= 4096);
            }
            other => panic!("unexpected error: {other}"),
        }
        let text = error.to_string();
        assert!(
            text.contains("did not become ready after 3 attempts (exit code 7); stderr:"),
            "{text}"
        );
        assert!(text.contains("UNIT_MARKER"), "{text}");
    }

    /// Disarms the deadline-expiry hook when a test exits or panics.
    struct DeadlineExpiredHookGuard;

    impl Drop for DeadlineExpiredHookGuard {
        fn drop(&mut self) {
            test_hooks::disarm();
        }
    }

    #[test]
    fn acquire_deadline_expired_child_exit_reports_not_ready() {
        let _roots = test_roots();
        test_hooks::arm_expire_on_child_exit();
        let _hook = DeadlineExpiredHookGuard;
        let temp = tempfile::tempdir().expect("tempdir");
        let plan = plan(
            launchable_cmd(temp.path()),
            "acquire_deadline_expired_child_exit_reports_not_ready",
            "/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem".to_owned(),
            Some(Duration::from_secs(10)),
        );
        let started = Instant::now();
        let error = match acquire(&plan) {
            Ok(_) => panic!("the child exited at the deadline"),
            Err(error) => error,
        };
        assert!(started.elapsed() < Duration::from_secs(10));
        match &error {
            SidecarError::Launch(LaunchError::NotReady {
                attempts,
                exit_code,
                tail,
            }) => {
                assert_eq!(*attempts, 1, "no retry after the deadline-expired exit");
                assert_eq!(*exit_code, Some(7));
                assert!(tail.contains("UNIT_MARKER"), "{tail}");
            }
            other => panic!("expected NotReady with the exit code, not Timeout: {other}"),
        }
    }

    #[test]
    fn launch_failure_diagnostic_names_executable_args_exit_code_and_tail() {
        let spec = LaunchSpec {
            executable: PathBuf::from(r"C:\sidecar\mock.exe"),
            args: Some("--flag \"a b\"".to_owned()),
            launch_timeout: None,
            idle_timeout: None,
            sha256: None,
        };
        let line = launch_failure_diagnostic(&spec, Some(7), "marker");
        assert_eq!(
            line,
            r#"flex-odbc: launched sidecar failed: executable=C:\sidecar\mock.exe args=--flag "a b" exit code=7 stderr=marker"#
        );

        let material = LaunchMaterial::mint().expect("mint the material");
        let token = material.token().expose();
        assert!(!line.contains(token));
        assert!(!line.contains("-----BEGIN"));
        assert!(!line.contains("-----END"));

        let no_args = LaunchSpec {
            args: None,
            ..spec.clone()
        };
        assert!(
            launch_failure_diagnostic(&no_args, Some(7), "marker").contains(" args=(none) "),
            "absent arguments render as (none)"
        );
        let blank_args = LaunchSpec {
            args: Some("  \t ".to_owned()),
            ..spec.clone()
        };
        assert!(
            launch_failure_diagnostic(&blank_args, Some(7), "marker").contains(" args=(none) "),
            "whitespace-only arguments render as (none)"
        );
        assert!(
            launch_failure_diagnostic(&spec, None, "marker").contains(" exit code=unknown "),
            "an unknown exit code renders as unknown"
        );
        assert!(
            launch_failure_diagnostic(&spec, Some(-1073741819), "marker")
                .contains(" exit code=-1073741819 "),
            "a negative exit code renders in decimal"
        );
        assert!(
            launch_failure_diagnostic(&spec, Some(7), "").contains(" stderr=(empty)"),
            "an empty tail renders as (empty)"
        );
    }

    /// Host-minted launch material (ADR 0021 decision 9).
    mod owned_material {
        use super::*;
        use std::sync::Arc;

        use rustls_pki_types::pem::PemObject;
        use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};

        fn leaf(material: &LaunchMaterial) -> CertificateDer<'static> {
            CertificateDer::from_pem_slice(material.cert_pem().expose())
                .expect("the minted certificate is PEM")
        }

        /// A child that stays alive past the material write without reading it.
        fn lingering_args() -> String {
            "/c ping -n 30 127.0.0.1 >nul".to_owned()
        }

        fn entry(executable: PathBuf) -> Arc<Entry> {
            Arc::new(Entry::new(LaunchSpec {
                executable,
                args: Some(lingering_args()),
                launch_timeout: None,
                idle_timeout: None,
                sha256: None,
            }))
        }

        #[test]
        fn mint_produces_a_self_signed_loopback_leaf() {
            let material = LaunchMaterial::mint().expect("mint the launch material");
            let leaf = leaf(&material);

            // Self-signed and valid for the loopback IP: the leaf verifies as
            // its own root for 127.0.0.1, which also proves the SAN.
            let cert = webpki::EndEntityCert::try_from(&leaf).expect("the minted leaf parses");
            let anchor =
                webpki::anchor_from_trusted_cert(&leaf).expect("the minted leaf is a trust anchor");
            cert.verify_for_usage(
                &[webpki::ring::ECDSA_P256_SHA256],
                &[anchor],
                &[],
                UnixTime::now(),
                webpki::KeyUsage::server_auth(),
                None,
                None,
            )
            .expect("the minted leaf verifies as its own root");
            let name =
                ServerName::IpAddress(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST).into());
            cert.verify_is_valid_for_subject_name(&name)
                .expect("the minted leaf is valid for IP 127.0.0.1");

            // The private key matches the leaf certificate.
            let parsed =
                rustls::server::ParsedCertificate::try_from(&leaf).expect("the minted leaf parses");
            let key = PrivateKeyDer::from_pem_slice(material.key_pem().expose())
                .expect("the minted key is unencrypted PEM");
            let signing = rustls::crypto::ring::sign::any_supported_type(&key)
                .expect("a supported signing key");
            let public = signing.public_key().expect("the key has a public key");
            assert_eq!(
                parsed.subject_public_key_info().as_ref(),
                public.as_ref(),
                "the private key matches the leaf certificate"
            );
        }

        #[test]
        fn frame_is_three_length_prefixed_blocks_in_order() {
            let material = LaunchMaterial::mint().expect("mint the launch material");
            let framed = material.frame();
            let bytes = framed.expose();

            let mut offset = 0;
            let mut blocks: Vec<&[u8]> = Vec::new();
            for _ in 0..3 {
                assert!(
                    bytes.len() >= offset + 4,
                    "a 4-byte length prefix is present"
                );
                let len = u32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .expect("a 4-byte little-endian prefix"),
                ) as usize;
                assert!(len > 0, "no block is empty");
                offset += 4;
                assert!(bytes.len() >= offset + len, "the block body is present");
                blocks.push(&bytes[offset..offset + len]);
                offset += len;
            }
            assert_eq!(offset, bytes.len(), "no trailing bytes");

            assert!(
                blocks[0].starts_with(b"-----BEGIN CERTIFICATE-----"),
                "the first block is the certificate PEM"
            );
            assert!(
                blocks[1].starts_with(b"-----BEGIN PRIVATE KEY-----"),
                "the second block is the PKCS#8 key PEM"
            );
            assert_eq!(
                blocks[2],
                material.token().expose().as_bytes(),
                "the third block is the token"
            );

            // The frozen sidecar parser accepts exactly this payload.
            let parsed = flex_odbc_server::LaunchMaterial::parse(bytes)
                .expect("the frozen parser accepts the host payload");
            assert_eq!(
                parsed.token.expose(),
                material.token().expose().as_str(),
                "the parsed token is the minted token"
            );
        }

        #[test]
        fn spki_pin_is_32_bytes_and_differs_between_mints() {
            let first = LaunchMaterial::mint().expect("first mint");
            let second = LaunchMaterial::mint().expect("second mint");
            assert_eq!(first.spki_sha256().len(), 32);
            assert_eq!(second.spki_sha256().len(), 32);
            assert_ne!(
                first.spki_sha256(),
                second.spki_sha256(),
                "every mint has its own key"
            );
            assert_ne!(
                first.token().expose(),
                second.token().expose(),
                "every mint has its own token"
            );
        }

        #[test]
        fn relaunch_mints_fresh_material() {
            let temp = tempfile::tempdir().expect("tempdir");
            let entry = entry(launchable_cmd(temp.path()));
            let (_, first_port, first) = entry.ensure_running(&[]).expect("the first spawn");
            drop(entry.fail_launch(&first));
            let (_, second_port, second) = entry.ensure_running(&[]).expect("the relaunch");
            drop(entry.fail_launch(&second));

            assert_ne!(first_port, second_port, "a relaunch draws a new port");
            assert_ne!(
                first.token().expose(),
                second.token().expose(),
                "a relaunch mints a fresh token"
            );
            assert_ne!(
                first.spki_sha256(),
                second.spki_sha256(),
                "a relaunch mints a fresh certificate"
            );
        }

        #[test]
        fn pin_accepts_the_matching_leaf_and_rejects_another() {
            let first = LaunchMaterial::mint().expect("first mint");
            let second = LaunchMaterial::mint().expect("second mint");
            let pin = first.pin();
            assert!(
                pin.accepts_leaf(&leaf(&first)),
                "the pin accepts the leaf it was minted from"
            );
            assert!(
                !pin.accepts_leaf(&leaf(&second)),
                "the pin rejects another child's leaf"
            );
            assert_eq!(pin.spki_sha256(), first.spki_sha256());
        }

        #[test]
        fn pin_records_a_mismatch() {
            let first = LaunchMaterial::mint().expect("first mint");
            let second = LaunchMaterial::mint().expect("second mint");
            let pin = first.pin();
            assert!(!pin.recorded_mismatch());
            assert!(pin.accepts_leaf(&leaf(&first)));
            assert!(!pin.recorded_mismatch(), "a match records nothing");
            assert!(!pin.accepts_leaf(&leaf(&second)));
            assert!(
                pin.recorded_mismatch(),
                "the verifier's clone shares the record, so the launcher can respawn"
            );
        }
    }
}
