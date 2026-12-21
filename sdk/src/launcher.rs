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
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::Engine;
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::error::{ConfigError, IpcError, LaunchError, SidecarError};
use crate::odbc::handles::Channel;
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
        let signing_key = rcgen::KeyPair::generate().map_err(|error| {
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

struct EntryState {
    run: RunState,
    child: Option<Child>,
    spec: LaunchSpec,
    /// The port the live child was told to bind.
    port: Option<u16>,
    /// The material minted for the live child; `None` when no child is running.
    material: Option<Arc<LaunchMaterial>>,
    /// The most recently stopped child's port; a new spawn never reuses it.
    last_port: Option<u16>,
    /// Every channel installed for this key, for the process idle stop.
    channels: Vec<Weak<Channel>>,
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

/// Why a readiness dial failed.
enum DialFailure {
    /// The child exited before it became ready. A child this acquire spawned
    /// is reaped and retried on a new port; an already-running child is not
    /// respawned.
    ChildExited,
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
            Self::ChildExited => SidecarError::Launch(LaunchError::ChildExited),
            Self::Deadline => launch_timeout_error(launch_timeout),
            Self::PinMismatch => SidecarError::Launch(LaunchError::PinMismatch),
            Self::Fatal(error) => error,
        }
    }
}

static REGISTRY: OnceLock<Mutex<HashMap<LaunchKey, Arc<Entry>>>> = OnceLock::new();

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
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(launch_timeout_error(launch_timeout));
        }
        let (ensured, port, material) = entry.ensure_running(&tried)?;
        tried.push(port);
        let spawned = matches!(&ensured, Ensured::Spawned);
        let dial = plan.for_launch_dial(port, material.token().clone(), material.pin());
        match entry.dial(&dial, &ensured, deadline) {
            Ok(sidecar) => return Ok(sidecar),
            Err(DialFailure::ChildExited | DialFailure::PinMismatch) if spawned => {
                attempts += 1;
                // Terminate and reap the failed child, record its port, and
                // draw a new one (with fresh material) for the next attempt.
                entry.fail_launch();
                if attempts >= MAX_LAUNCH_ATTEMPTS {
                    return Err(SidecarError::Launch(LaunchError::NotReady {
                        attempts: attempts as u32,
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
                        if !state.child.as_mut().is_some_and(platform::child_exited) {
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
                Ok((child, material)) => {
                    state.child = Some(child);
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
        if let Some(mut child) = child {
            platform::terminate_child(&mut child);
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
    ) -> Result<Arc<Sidecar>, DialFailure> {
        loop {
            if self.child_has_exited() {
                return Err(DialFailure::ChildExited);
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
                            self.fail_launch();
                        }
                        return Err(DialFailure::Fatal(error));
                    }
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        if matches!(ensured, Ensured::Spawned) {
                            self.fail_launch();
                            return Err(DialFailure::Deadline);
                        }
                        return Err(DialFailure::Fatal(error));
                    }
                    std::thread::sleep(RETRY_INTERVAL);
                }
            }
        }
    }

    fn child_has_exited(&self) -> bool {
        let mut state = self.lock();
        state.child.as_mut().is_some_and(platform::child_exited)
    }

    /// Terminate and reap the child after a launch failure and record the
    /// process gone, so the next attempt spawns fresh on a new port.
    fn fail_launch(&self) {
        let child = {
            let mut state = self.lock();
            let child = state.child.take();
            state.run = RunState::Gone;
            state.last_port = state.port.take();
            state.material = None;
            state.started_at = None;
            state.idle_deadline = None;
            self.changed.notify_all();
            child
        };
        if let Some(mut child) = child {
            platform::terminate_child(&mut child);
        }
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

/// Spawn the child with the configured arguments followed by the host-owned
/// `--bind 127.0.0.1:<port>` and the bare launch-material flag, write the
/// minted material to the child's stdin, and assign it to the host-exit job.
/// The private key is dropped after the write; only the token and pin remain
/// in the returned material. A nesting refusal is reported and is not fatal.
fn spawn(spec: &LaunchSpec, port: u16) -> Result<(Child, Arc<LaunchMaterial>), SidecarError> {
    crate::config::recheck_launch_path(&spec.executable, spec.sha256)?;
    let args = launch_args(spec.args.as_deref(), port);

    let mut material = LaunchMaterial::mint()?;
    let framed = material.frame();
    let (mut child, mut stdin) =
        platform::spawn_child(&spec.executable, Some(&args)).map_err(|error| {
            crate::trace::warn(format_args!(
                "flex-odbc: could not start the launched sidecar {}: {error}",
                spec.executable.display()
            ));
            SidecarError::Config(ConfigError::InvalidLaunchPath {
                value: spec.executable.display().to_string(),
                reason: "the sidecar process could not be started",
            })
        })?;
    if let Err(error) = stdin.write_all(framed.expose()) {
        platform::terminate_child(&mut child);
        return Err(launch_material_error(format!(
            "the launch material could not be written to the sidecar's stdin: {error}"
        )));
    }
    drop(stdin);
    drop(framed);
    material.discard_key();

    if let Err(error) = platform::keep_child_on_host_exit(&child) {
        crate::trace::warn(format_args!(
            "flex-odbc: could not keep the launched sidecar in the host job: {error}"
        ));
    }
    Ok((child, Arc::new(material)))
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
pub(crate) fn register_channel(key: &LaunchKey, channel: Weak<Channel>) {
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
        let channels: Vec<Arc<Channel>> = state.channels.iter().filter_map(Weak::upgrade).collect();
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
        let mut claimed: Vec<Arc<Channel>> = Vec::with_capacity(channels.len());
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
        if let Some(mut child) = child {
            platform::terminate_child(&mut child);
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
    use super::*;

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
        let path = temp.path().join("sidecar.exe");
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
        let (mut child, _material) = spawn(&spec, 0).expect("a matching pin spawns");
        assert!(
            matches!(child.try_wait(), Ok(None)),
            "the child is running after the spawn"
        );
        platform::terminate_child(&mut child);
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

    fn cmd() -> PathBuf {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("System32")
            .join("cmd.exe")
    }

    /// Copy `cmd.exe` into `dir` so its DACL grants write only to the current
    /// user, Administrators, and SYSTEM (System32's copy is writable by
    /// TrustedInstaller, which the launch check does not accept).
    fn launchable_cmd(dir: &std::path::Path) -> PathBuf {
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

        let lines = wait_for_lines(&log, 3, Duration::from_secs(5));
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

        let lines = wait_for_lines(&log, 1, Duration::from_secs(5));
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

        let (ensured, first, _material) = entry.ensure_running(&[]).expect("the first spawn");
        assert!(matches!(ensured, Ensured::Spawned));
        wait_for_lines(&log, 1, Duration::from_secs(5));

        entry.fail_launch();
        let (ensured, second, _material) = entry.ensure_running(&[]).expect("the relaunch");
        assert!(matches!(ensured, Ensured::Spawned));
        let lines = wait_for_lines(&log, 2, Duration::from_secs(5));
        assert_eq!(lines.len(), 2);
        assert_eq!(logged_port(&lines[0]), first, "the child was told its port");
        assert_eq!(
            logged_port(&lines[1]),
            second,
            "the child was told its port"
        );
        assert_ne!(first, second, "a relaunch never reuses the stopped port");
        entry.fail_launch();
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
            entry.fail_launch();
            let (_, second_port, second) = entry.ensure_running(&[]).expect("the relaunch");
            entry.fail_launch();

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
