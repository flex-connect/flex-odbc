//! The process-wide registry of host-launched sidecars (ADR 0021).
//!
//! One entry serves every environment of one driver key and endpoint, so one
//! launched process backs all of them. The entry owns the child, the idle
//! timer, and the relaunch path; an environment owns its own channel and
//! session exactly as with an operator-started sidecar.
//!
//! The global registry lock is held only for the map lookup or insert. Spawn,
//! dial, I/O, and channel work always happen after it is released, and the
//! per-entry state lock is never held across them either.

use std::collections::HashMap;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::error::{ConfigError, IpcError, SidecarError};
use crate::odbc::handles::Channel;
use crate::platform;
use crate::sidecar::Sidecar;
use crate::transport::{GrpcClientPlan, LaunchPlan};

/// The process-wide launcher key: the driver key and the endpoint.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct LaunchKey {
    pub driver: String,
    pub host: String,
    pub port: u16,
}

/// How often the readiness dial retries a connection-level failure.
const RETRY_INTERVAL: Duration = Duration::from_millis(25);

/// The bound on one readiness TCP probe.
const PROBE_TIMEOUT: Duration = Duration::from_millis(100);

/// How long a freshly spawned child may accept TCP before its TLS listener is
/// ready. Inside this window a connection-level failure is retried even when
/// the endpoint accepts; after it, an accepting endpoint with a failed TLS
/// handshake is a trust or TLS rejection and fails immediately.
const READINESS_SETTLE: Duration = Duration::from_secs(2);

/// The fixed values of one launched entry; they never change for a key.
#[derive(Clone)]
struct LaunchSpec {
    executable: PathBuf,
    args: Option<String>,
    launch_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
}

impl LaunchSpec {
    fn from_plan(plan: &LaunchPlan) -> Self {
        Self {
            executable: plan.executable.clone(),
            args: plan.args.clone(),
            launch_timeout: plan.launch_timeout,
            idle_timeout: plan.idle_timeout,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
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
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, EntryState>) -> MutexGuard<'a, EntryState> {
        self.changed
            .wait(state)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait_timeout<'a>(
        &self,
        state: MutexGuard<'a, EntryState>,
        timeout: Duration,
    ) -> MutexGuard<'a, EntryState> {
        self.changed
            .wait_timeout(state, timeout)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0
    }

    fn start_idle_thread(self: &Arc<Self>) {
        if self.lock().spec.idle_timeout.is_none() {
            return;
        }
        let weak = Arc::downgrade(self);
        match std::thread::Builder::new()
            .name("flex-odbc-launch-idle".to_owned())
            .spawn(move || idle_loop(weak))
        {
            Ok(handle) => *lock(&self.idle_thread) = Some(handle),
            Err(error) => {
                eprintln!("flex-odbc: could not start the launch idle timer: {error}");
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

static REGISTRY: OnceLock<Mutex<HashMap<LaunchKey, Arc<Entry>>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<LaunchKey, Arc<Entry>>> {
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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

/// Acquire a sidecar for one environment. In launch mode this spawns the
/// child if needed, dials with retry under the readiness deadline, and returns
/// the established transport.
pub fn acquire(plan: &GrpcClientPlan) -> Result<Arc<Sidecar>, SidecarError> {
    let Some(launch) = plan.launch.as_ref() else {
        return Sidecar::connect_grpc(plan).map(Arc::new);
    };
    let entry = entry_for(launch);
    let ensured = entry.ensure_running()?;
    entry.dial(plan, ensured)
}

/// Mark one environment's establishment in progress, so the idle stop does not
/// end the child between spawn and channel install. Dropping the guard ends it.
pub struct Establishing {
    entry: Arc<Entry>,
}

impl Drop for Establishing {
    fn drop(&mut self) {
        let mut state = self.entry.lock();
        state.establishing = state.establishing.saturating_sub(1);
        self.entry.changed.notify_all();
    }
}

/// Hold the idle stop off for the environment that is establishing `plan`.
pub fn establishing(plan: &LaunchPlan) -> Establishing {
    let entry = entry_for(plan);
    {
        let mut state = entry.lock();
        state.establishing = state.establishing.saturating_add(1);
    }
    Establishing { entry }
}

impl Entry {
    /// Ensure a live child, spawning one (or a replacement) when needed.
    fn ensure_running(self: &Arc<Self>) -> Result<Ensured, SidecarError> {
        loop {
            let spec = {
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
                            return Ok(Ensured::AlreadyRunning);
                        }
                        // A crashed shared process: reap it and launch a
                        // replacement for this environment.
                        state.run = RunState::Gone;
                        state.idle_deadline = None;
                    }
                    RunState::Spawning => {
                        state = self.wait(state);
                        continue;
                    }
                    RunState::Gone => {}
                }
                state.run = RunState::Spawning;
                state.spec.clone()
            };
            self.reap_exited();
            let spawned = spawn(&spec);
            let mut state = self.lock();
            match spawned {
                Ok(child) => {
                    state.child = Some(child);
                    state.run = RunState::Running;
                    state.started_at = Some(Instant::now());
                    state.idle_deadline = spec.idle_timeout.map(|timeout| Instant::now() + timeout);
                    self.changed.notify_all();
                    return Ok(Ensured::Spawned);
                }
                Err(error) => {
                    state.run = RunState::Gone;
                    state.started_at = None;
                    state.idle_deadline = None;
                    self.changed.notify_all();
                    return Err(error);
                }
            }
        }
    }

    /// Take and reap a child that already exited. No lock is held across the
    /// reap.
    fn reap_exited(&self) {
        let child = self.lock().child.take();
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
        ensured: Ensured,
    ) -> Result<Arc<Sidecar>, SidecarError> {
        let launch_timeout = self.lock().spec.launch_timeout;
        let deadline = launch_timeout.map(|timeout| Instant::now() + timeout);
        loop {
            if self.child_has_exited() {
                if matches!(ensured, Ensured::Spawned) {
                    self.fail_launch();
                }
                return Err(SidecarError::Launch(
                    "the launched sidecar exited before it became ready".to_owned(),
                ));
            }
            match Sidecar::connect_grpc(plan) {
                Ok(sidecar) => return Ok(Arc::new(sidecar)),
                Err(error) => {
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
                        return Err(error);
                    }
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        if matches!(ensured, Ensured::Spawned) {
                            self.fail_launch();
                            return Err(SidecarError::Launch(format!(
                                "the launched sidecar did not accept a connection within {} ms",
                                launch_timeout.map_or(0, |timeout| timeout.as_millis())
                            )));
                        }
                        return Err(error);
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
    /// process gone, so the next attempt spawns fresh.
    fn fail_launch(&self) {
        let child = {
            let mut state = self.lock();
            let child = state.child.take();
            state.run = RunState::Gone;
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

/// Spawn the child and assign it to the host-exit job. A nesting refusal is
/// reported and is not fatal.
fn spawn(spec: &LaunchSpec) -> Result<Child, SidecarError> {
    let child = platform::spawn_child(&spec.executable, spec.args.as_deref()).map_err(|error| {
        eprintln!(
            "flex-odbc: could not start the launched sidecar {}: {error}",
            spec.executable.display()
        );
        SidecarError::Config(ConfigError::InvalidLaunchPath {
            value: spec.executable.display().to_string(),
            reason: "the sidecar process could not be started",
        })
    })?;
    if let Err(error) = platform::keep_child_on_host_exit(&child) {
        eprintln!("flex-odbc: could not keep the launched sidecar in the host job: {error}");
    }
    Ok(child)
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
pub fn register_channel(key: &LaunchKey, channel: Weak<Channel>) {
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
pub fn connection_opened(key: &LaunchKey) {
    let Some(entry) = lookup(key) else {
        return;
    };
    let mut state = entry.lock();
    state.connected = state.connected.saturating_add(1);
    state.idle_deadline = None;
    entry.changed.notify_all();
}

/// A connection closed: re-arm the idle stop when it was the last one.
pub fn connection_closed(key: &LaunchKey) {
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
pub fn request_completed(key: &LaunchKey) {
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
pub fn release(key: &LaunchKey) {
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
fn idle_loop(entry: Weak<Entry>) {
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
        let deadline = state
            .idle_deadline
            .expect("the idle deadline was checked above");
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
        }))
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
}
