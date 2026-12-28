//! The environment's single gRPC channel and its idle close.
//!
//! One channel serves every connection under an environment (ADR 0007 §5).
//! When no request is in flight, no connection is connected, and
//! `TransportIdleTimeoutMs` has elapsed since the last request completed, the
//! idle thread closes the channel without sending `free_env`. A later
//! sidecar-backed call re-establishes it with the retained plan through
//! [`super::Environment::acquire`].
//!
//! The state mutex serializes channel acquisition and the close decision, and
//! the idle thread never holds an [`Environment`](super::Environment). It holds
//! only a [`Weak`] to this object, so freeing the handle always joins it.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::error::IpcError;
use crate::launcher::{self, LaunchKey};
use crate::sidecar::SidecarClient;
use crate::sync::CondvarExt;
use crate::transport::GrpcClientPlan;

use super::lock;

/// Why a caller could not use the channel without reopening it.
pub(super) enum Reopen {
    /// The channel is open; a request slot is already reserved.
    Acquired(Arc<dyn SidecarClient>),
    /// The channel was idle-closed; the caller owns the reopen.
    Plan(Box<GrpcClientPlan>),
    /// No reopen is possible: host-only, dead, or the environment is stopping.
    Closed,
}

/// The slot a notification-only request reserved on the channel.
pub(super) enum Reservation {
    /// The channel is open and the in-flight slot is held.
    Acquired(Arc<dyn SidecarClient>),
    /// No session exists: host-only, or idle-closed after its server session
    /// ended with the channel.
    NoSession,
    /// A transport failure, free, or shutdown terminated the channel.
    Dead,
}

/// A reserved in-flight slot on the channel.
///
/// Dropping it records the request's completion so the idle clock restarts and
/// a waiting close re-evaluates.
pub(super) struct Active {
    channel: Arc<Channel>,
    pub(super) sidecar: Arc<dyn SidecarClient>,
}

impl Drop for Active {
    fn drop(&mut self) {
        self.channel.complete();
    }
}

enum ChannelState {
    /// No plan was ever installed (a configuration failure).
    HostOnly,
    Open(Arc<dyn SidecarClient>),
    /// Closed by the idle thread and reopenable with the retained plan.
    IdleClosed,
    /// Terminated by a transport failure, free, or shutdown.
    Dead,
}

struct ChannelData {
    state: ChannelState,
    plan: Option<GrpcClientPlan>,
    /// The launcher entry this channel belongs to in launch mode.
    launch_key: Option<LaunchKey>,
    /// `Some` closes an idle channel; `None` (the value `0`) disables it.
    idle_timeout: Option<Duration>,
    /// Requests holding a reserved slot (data, cancel, or auth refresh).
    in_flight: usize,
    /// Connections currently reporting `connected`.
    connected: usize,
    last_complete: Instant,
    reopening: bool,
    stopping: bool,
    /// The idle thread was halted for a process stop and must be restarted on
    /// the next reopen.
    idle_halted: bool,
    /// A process idle stop reserved this idle channel; a concurrent acquire
    /// waits until the stop takes it (IdleClosed) or releases it.
    stop_claim: bool,
}

/// The single channel and lifecycle state of one ODBC environment.
pub(crate) struct Channel {
    data: Mutex<ChannelData>,
    changed: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl crate::launcher::LauncherChannel for Channel {
    fn is_idle(&self) -> bool {
        Channel::is_idle(self)
    }

    fn claim_process_stop(&self) -> bool {
        Channel::claim_process_stop(self)
    }

    fn release_process_stop_claim(&self) {
        Channel::release_process_stop_claim(self);
    }

    fn close_for_process_stop(&self) {
        Channel::close_for_process_stop(self);
    }
}

impl Channel {
    pub(super) fn new() -> Self {
        Self {
            data: Mutex::new(ChannelData {
                state: ChannelState::HostOnly,
                plan: None,
                launch_key: None,
                idle_timeout: None,
                in_flight: 0,
                connected: 0,
                last_complete: Instant::now(),
                reopening: false,
                stopping: false,
                idle_halted: false,
                stop_claim: false,
            }),
            changed: Condvar::new(),
            thread: Mutex::new(None),
        }
    }

    fn data(&self) -> MutexGuard<'_, ChannelData> {
        lock(&self.data)
    }

    /// The transport backstop that bounds a wait with no ODBC deadline.
    ///
    /// Before a plan is installed the default applies; a configured
    /// `TransportMaxCallMs` replaces it once the channel is established.
    pub(super) fn backstop(&self) -> Duration {
        self.data()
            .plan
            .as_ref()
            .map_or(crate::config::DEFAULT_TRANSPORT_MAX_CALL, |plan| {
                plan.max_call
            })
    }

    /// Install a freshly established channel and arm the idle thread.
    pub(super) fn install(self: &Arc<Self>, sidecar: Arc<dyn SidecarClient>, plan: GrpcClientPlan) {
        let idle_timeout = plan.idle_timeout;
        let launch_key = plan.launch.as_ref().map(|launch| launch.key.clone());
        {
            let mut data = self.data();
            data.state = ChannelState::Open(sidecar);
            data.plan = Some(plan);
            data.launch_key = launch_key;
            data.idle_timeout = idle_timeout;
            data.last_complete = Instant::now();
            data.reopening = false;
            data.idle_halted = false;
            data.stop_claim = false;
            self.changed.notify_all();
        }
        self.ensure_thread();
    }

    /// Reserve an in-flight slot for a notification-only teardown frame.
    ///
    /// Unlike [`Channel::reserve`], this reports why no slot was available, so
    /// the caller can tell a channel with no session (nothing to notify) from
    /// one a transport failure or shutdown ended (a real failure).
    pub(super) fn reserve_notice(&self) -> Reservation {
        let mut data = self.data();
        if data.stop_claim {
            // A process idle stop claimed this channel; the notice has no
            // session to send on and must not take a slot the stop expects free.
            return Reservation::NoSession;
        }
        let sidecar = match &data.state {
            ChannelState::Open(sidecar) => Some(Arc::clone(sidecar)),
            _ => None,
        };
        if let Some(sidecar) = sidecar {
            data.in_flight += 1;
            return Reservation::Acquired(sidecar);
        }
        match &data.state {
            ChannelState::Dead => Reservation::Dead,
            _ => Reservation::NoSession,
        }
    }

    /// Reserve an in-flight slot on the open channel, without reopening.
    pub(super) fn reserve(&self) -> Option<Arc<dyn SidecarClient>> {
        let mut data = self.data();
        let sidecar = match &data.state {
            ChannelState::Open(sidecar) => Some(Arc::clone(sidecar)),
            _ => None,
        };
        if sidecar.is_some() {
            data.in_flight += 1;
        }
        sidecar
    }

    /// Reserve a slot on the open channel, or claim the reopen.
    ///
    /// While another caller reopens, this waits on the condition variable
    /// without holding the state lock; it never waits behind an RPC. Production
    /// callers use [`Channel::begin_reopen_until`], which bounds that wait.
    #[cfg(test)]
    pub(super) fn begin_reopen(&self) -> Reopen {
        let mut data = self.data();
        loop {
            if data.stopping {
                return Reopen::Closed;
            }
            if data.stop_claim {
                // A process idle stop reserved this idle channel; wait for it
                // to take the channel (IdleClosed, then reopen) or release it
                // (another channel was busy).
                data = self.changed.wait_recover(data);
                continue;
            }
            if let ChannelState::Open(sidecar) = &data.state {
                let sidecar = Arc::clone(sidecar);
                data.in_flight += 1;
                return Reopen::Acquired(sidecar);
            }
            if matches!(&data.state, ChannelState::IdleClosed) {
                if data.reopening {
                    data = self.changed.wait_recover(data);
                    continue;
                }
                let Some(plan) = data.plan.clone() else {
                    return Reopen::Closed;
                };
                data.reopening = true;
                return Reopen::Plan(Box::new(plan));
            }
            return Reopen::Closed;
        }
    }

    /// Reserve a slot on the open channel, or claim the reopen, waiting no
    /// later than `deadline`.
    ///
    /// The reopen and stop-claim waits are bounded by the operation's absolute
    /// deadline, so a call queued behind another caller's reopen cannot wait
    /// without limit. Expiry reports [`IpcError::Timeout`].
    pub(super) fn begin_reopen_until(&self, deadline: Option<Instant>) -> Result<Reopen, IpcError> {
        let mut data = self.data();
        loop {
            if data.stopping {
                return Ok(Reopen::Closed);
            }
            if data.stop_claim {
                // A process idle stop reserved this idle channel; wait for it
                // to take the channel (IdleClosed, then reopen) or release it
                // (another channel was busy).
                data = self.wait_for_change(data, deadline)?;
                continue;
            }
            if let ChannelState::Open(sidecar) = &data.state {
                let sidecar = Arc::clone(sidecar);
                data.in_flight += 1;
                return Ok(Reopen::Acquired(sidecar));
            }
            if matches!(&data.state, ChannelState::IdleClosed) {
                if data.reopening {
                    data = self.wait_for_change(data, deadline)?;
                    continue;
                }
                let Some(plan) = data.plan.clone() else {
                    return Ok(Reopen::Closed);
                };
                data.reopening = true;
                return Ok(Reopen::Plan(Box::new(plan)));
            }
            return Ok(Reopen::Closed);
        }
    }

    /// Wait on the channel condition variable no later than `deadline`.
    ///
    /// `None` waits without a bound. An expired wait reports
    /// [`IpcError::Timeout`]; a spurious wakeup with time left returns to the
    /// caller's loop.
    fn wait_for_change<'a>(
        &'a self,
        data: MutexGuard<'a, ChannelData>,
        deadline: Option<Instant>,
    ) -> Result<MutexGuard<'a, ChannelData>, IpcError> {
        let Some(deadline) = deadline else {
            return Ok(self.changed.wait_recover(data));
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (data, timeout) = self.changed.wait_timeout_recover(data, remaining);
        if timeout.timed_out() {
            return Err(IpcError::Timeout {
                deadline_ms: u64::try_from(remaining.as_millis()).unwrap_or(u64::MAX),
            });
        }
        Ok(data)
    }

    /// Install the reopened channel and reserve the caller's request slot.
    ///
    /// Returns `None` when a concurrent stop claimed the channel while the
    /// reopen ran; the freshly established sidecar is shut down instead of
    /// being installed, so `SQLFreeHandle(ENV)` cannot leave an open channel
    /// behind.
    pub(super) fn finish_reopen(
        self: &Arc<Self>,
        sidecar: Arc<dyn SidecarClient>,
    ) -> Option<Active> {
        {
            let mut data = self.data();
            if data.stopping {
                drop(data);
                sidecar.shutdown();
                return None;
            }
            data.state = ChannelState::Open(Arc::clone(&sidecar));
            data.reopening = false;
            data.in_flight += 1;
            data.last_complete = Instant::now();
            data.idle_halted = false;
            data.stop_claim = false;
            self.changed.notify_all();
        }
        self.ensure_thread();
        Some(Active {
            channel: Arc::clone(self),
            sidecar,
        })
    }

    /// Reserve the already-open channel for a reopen claimant that won a race.
    pub(super) fn finish_acquired(self: &Arc<Self>, sidecar: Arc<dyn SidecarClient>) -> Active {
        Active {
            channel: Arc::clone(self),
            sidecar,
        }
    }

    /// Release the reopen claim after an establishment failure.
    pub(super) fn reopen_failed(&self) {
        let mut data = self.data();
        data.reopening = false;
        self.changed.notify_all();
    }

    /// Record one completed request.
    fn complete(&self) {
        let launch_key = {
            let mut data = self.data();
            data.in_flight = data.in_flight.saturating_sub(1);
            data.last_complete = Instant::now();
            self.changed.notify_all();
            data.launch_key.clone()
        };
        if let Some(key) = launch_key {
            launcher::request_completed(&key);
        }
    }

    pub(super) fn connection_connected(&self) {
        let launch_key = {
            let mut data = self.data();
            data.connected += 1;
            self.changed.notify_all();
            data.launch_key.clone()
        };
        if let Some(key) = launch_key {
            launcher::connection_opened(&key);
        }
    }

    pub(super) fn connection_disconnected(&self) {
        let launch_key = {
            let mut data = self.data();
            data.connected = data.connected.saturating_sub(1);
            self.changed.notify_all();
            data.launch_key.clone()
        };
        if let Some(key) = launch_key {
            launcher::connection_closed(&key);
        }
    }

    /// The launcher entry this channel belongs to, if it is in launch mode.
    pub(crate) fn launch_key(&self) -> Option<LaunchKey> {
        self.data().launch_key.clone()
    }

    /// The existing channel idle condition: no request in flight and no
    /// connected connection.
    pub(crate) fn is_idle(&self) -> bool {
        let data = self.data();
        data.in_flight == 0 && data.connected == 0
    }

    /// Reserve this idle channel for a process idle stop.
    ///
    /// Returns `false` without changing anything when the channel is busy, so
    /// the stop defers to the next completion. A concurrent acquire waits on
    /// the claim instead of using a channel that is about to be closed.
    pub(crate) fn claim_process_stop(&self) -> bool {
        let mut data = self.data();
        if data.in_flight == 0 && data.connected == 0 {
            data.stop_claim = true;
            self.changed.notify_all();
            true
        } else {
            false
        }
    }

    /// Release a claim that was not followed by a stop because another channel
    /// was busy, so a waiting acquire can use the open channel again.
    pub(crate) fn release_process_stop_claim(&self) {
        let mut data = self.data();
        data.stop_claim = false;
        self.changed.notify_all();
    }

    /// Close an open channel for a process idle stop.
    ///
    /// Unlike [`Channel::stop_and_take`], the channel is not made `Dead`: it
    /// stops and joins its idle thread without `stopping`, takes the sidecar
    /// without sending `free_env`, shuts it down, and leaves the retained plan
    /// so the existing reopen path re-dials the relaunched child.
    pub(crate) fn close_for_process_stop(&self) {
        {
            let mut data = self.data();
            data.idle_halted = true;
            self.changed.notify_all();
        }
        let handle = lock(&self.thread).take();
        if let Some(handle) = handle
            && handle.thread().id() != thread::current().id()
        {
            drop(handle.join());
        }
        let sidecar = {
            let mut data = self.data();
            // Clear the claim and move to `IdleClosed` under one lock, so a
            // waiting acquire sees a reopenable channel, never an open one.
            data.stop_claim = false;
            let sidecar = match std::mem::replace(&mut data.state, ChannelState::IdleClosed) {
                ChannelState::Open(sidecar) => Some(sidecar),
                other => {
                    data.state = other;
                    None
                }
            };
            self.changed.notify_all();
            sidecar
        };
        if let Some(sidecar) = sidecar {
            sidecar.shutdown();
        }
    }

    /// Test-only: mark the channel idle-closed, as the idle thread would.
    #[cfg(test)]
    pub(super) fn mark_idle_closed(&self) {
        let mut data = self.data();
        data.state = ChannelState::IdleClosed;
    }

    /// The installed sidecar, if the channel is open.
    pub(super) fn sidecar(&self) -> Option<Arc<dyn SidecarClient>> {
        match &self.data().state {
            ChannelState::Open(sidecar) => Some(Arc::clone(sidecar)),
            _ => None,
        }
    }

    /// Stop and join the idle thread, then take an open sidecar.
    ///
    /// An idle-closed channel yields `None`: it already sent nothing to the
    /// sidecar and its server session is gone.
    pub(super) fn stop_and_take(&self) -> Option<Arc<dyn SidecarClient>> {
        self.stop();
        let mut data = self.data();
        match std::mem::replace(&mut data.state, ChannelState::Dead) {
            ChannelState::Open(sidecar) => Some(sidecar),
            _ => None,
        }
    }

    /// Stop and join the idle thread. Idempotent.
    pub(super) fn stop(&self) {
        {
            let mut data = self.data();
            data.stopping = true;
            self.changed.notify_all();
        }
        let handle = lock(&self.thread).take();
        if let Some(handle) = handle
            && handle.thread().id() != thread::current().id()
        {
            drop(handle.join());
        }
    }

    fn ensure_thread(self: &Arc<Self>) {
        {
            let data = self.data();
            if data.stopping || data.idle_halted || data.idle_timeout.is_none() {
                return;
            }
        }
        let mut handle = lock(&self.thread);
        if handle.is_some() {
            return;
        }
        let weak = Arc::downgrade(self);
        match thread::Builder::new()
            .name("flex-odbc-idle".to_owned())
            .spawn(move || idle_loop(&weak))
        {
            Ok(spawned) => *handle = Some(spawned),
            Err(error) => crate::trace::warn(format_args!(
                "flex-odbc: could not start the idle timer: {error}"
            )),
        }
    }
}

/// Releases an idle-reopen claim on every exit that does not install a channel.
///
/// `Channel::reopen_failed` is idempotent: it clears the claim and wakes the
/// callers waiting on it, so it is safe after an explicit failure path too.
pub(super) struct ReopenClaim<'a> {
    channel: &'a Channel,
    installed: bool,
}

impl<'a> ReopenClaim<'a> {
    pub(super) fn claimed(channel: &'a Channel) -> Self {
        Self {
            channel,
            installed: false,
        }
    }

    /// Mark the channel installed so the claim is left in place.
    pub(super) fn disarm(mut self) {
        self.installed = true;
    }
}

impl Drop for ReopenClaim<'_> {
    fn drop(&mut self) {
        if !self.installed {
            self.channel.reopen_failed();
        }
    }
}

/// The instant an open, quiet channel with no connected handle becomes idle.
///
/// `None` means no close is pending: the channel is closed, a request or a
/// connected handle is active, or the idle close is disabled.
fn idle_deadline(
    open: bool,
    in_flight: usize,
    connected: usize,
    idle_timeout: Option<Duration>,
    last_complete: Instant,
) -> Option<Instant> {
    if !open || in_flight != 0 || connected != 0 {
        return None;
    }
    idle_timeout.and_then(|timeout| last_complete.checked_add(timeout))
}

/// The close/wait loop of one environment's idle thread.
fn idle_loop(channel: &Weak<Channel>) {
    loop {
        let Some(channel) = channel.upgrade() else {
            return;
        };
        let mut data = channel.data();
        if data.stopping || data.idle_halted {
            return;
        }
        let deadline = idle_deadline(
            matches!(&data.state, ChannelState::Open(_)),
            data.in_flight,
            data.connected,
            data.idle_timeout,
            data.last_complete,
        );
        let Some(deadline) = deadline else {
            // Wait for a request, a disconnect, a reopen, or stop.
            data = channel.changed.wait_recover(data);
            continue;
        };
        let now = Instant::now();
        if now < deadline {
            let wait = deadline - now;
            drop(channel.changed.wait_timeout_recover(data, wait));
            continue;
        }
        // Eligible and elapsed: take the channel under the same lock that
        // closes it, so a concurrent request can only see `Open` (and reserve
        // a slot) or `IdleClosed` (and reopen).
        let sidecar = match std::mem::replace(&mut data.state, ChannelState::IdleClosed) {
            ChannelState::Open(sidecar) => Some(sidecar),
            other => {
                data.state = other;
                None
            }
        };
        drop(data);
        if let Some(sidecar) = sidecar {
            sidecar.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;
    use crate::sidecar::test_support::FakeSidecarClient;

    fn plan(idle_timeout: Option<Duration>) -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        }
    }

    fn idle_closed(idle_timeout: Option<Duration>) -> Arc<Channel> {
        let channel = Arc::new(Channel::new());
        {
            let mut data = channel.data();
            data.state = ChannelState::IdleClosed;
            data.plan = Some(plan(idle_timeout));
            data.idle_timeout = idle_timeout;
        }
        channel
    }

    #[test]
    fn idle_deadline_requires_no_request_and_no_connected_handle() {
        let last = Instant::now();
        let timeout = Duration::from_millis(50);
        assert_eq!(
            idle_deadline(true, 0, 0, Some(timeout), last),
            last.checked_add(timeout)
        );
        assert_eq!(idle_deadline(true, 1, 0, Some(timeout), last), None);
        assert_eq!(idle_deadline(true, 0, 1, Some(timeout), last), None);
        assert_eq!(idle_deadline(false, 0, 0, Some(timeout), last), None);
        assert_eq!(idle_deadline(true, 0, 0, None, last), None);
    }

    #[test]
    fn host_only_channel_never_reopens() {
        let channel = Arc::new(Channel::new());
        assert!(matches!(channel.begin_reopen(), Reopen::Closed));
        assert!(channel.reserve().is_none());
    }

    #[test]
    fn idle_closed_channel_reopens_and_retries_after_a_failure() {
        let channel = idle_closed(Some(Duration::from_millis(25)));
        match channel.begin_reopen() {
            Reopen::Plan(retained) => {
                assert_eq!(retained.idle_timeout, Some(Duration::from_millis(25)));
            }
            _ => panic!("an idle-closed channel hands the caller the reopen"),
        }

        channel.reopen_failed();
        assert!(
            matches!(channel.begin_reopen(), Reopen::Plan(_)),
            "a failed reopen leaves the environment reusable for a later retry"
        );
    }

    #[test]
    fn disabled_idle_close_has_no_deadline() {
        let last = Instant::now();
        assert_eq!(idle_deadline(true, 0, 0, None, last), None);
    }

    #[test]
    fn begin_reopen_until_expires_while_another_caller_reopens() {
        let channel = idle_closed(Some(Duration::from_millis(25)));
        // The first caller claims the reopen; the channel stays idle-closed
        // with `reopening` set until `finish_reopen` or `reopen_failed`.
        assert!(matches!(channel.begin_reopen(), Reopen::Plan(_)));

        let started = Instant::now();
        let error =
            match channel.begin_reopen_until(Some(Instant::now() + Duration::from_millis(50))) {
                Ok(_) => panic!("a concurrent reopen must expire the caller's deadline"),
                Err(error) => error,
            };

        assert!(matches!(error, IpcError::Timeout { .. }));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the bounded reopen wait took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn claimed_channel_reports_no_session_and_keeps_slot_free() {
        let channel = Arc::new(Channel::new());
        let client = Arc::new(FakeSidecarClient::new());
        channel.install(client.clone(), plan(None));

        assert!(
            channel.claim_process_stop(),
            "an idle open channel must be claimable"
        );
        assert!(
            matches!(channel.reserve_notice(), Reservation::NoSession),
            "a claimed channel must report NoSession"
        );
        assert_eq!(
            channel.data().in_flight,
            0,
            "a refused notice must not increment in_flight"
        );
        assert!(
            client.requests().is_empty(),
            "a refused notice must not touch the sidecar"
        );

        channel.release_process_stop_claim();
        let sidecar = match channel.reserve_notice() {
            Reservation::Acquired(sidecar) => sidecar,
            _ => panic!("a released claim must let the notice acquire"),
        };
        assert_eq!(channel.data().in_flight, 1);
        let active = channel.finish_acquired(sidecar);
        drop(active);
        assert_eq!(channel.data().in_flight, 0);
        assert!(
            channel.claim_process_stop(),
            "the idle channel is claimable again after the notice completes"
        );
    }

    #[test]
    fn claim_process_stop_and_reserve_notice_never_overlap() {
        let channel = Arc::new(Channel::new());
        let client = Arc::new(FakeSidecarClient::new());
        channel.install(client, plan(None));

        const ITERATIONS: usize = 1_000;
        for _ in 0..ITERATIONS {
            let (claimed, active) = thread::scope(|scope| {
                let barrier = Arc::new(Barrier::new(3));
                let claim_channel = Arc::clone(&channel);
                let claim_barrier = Arc::clone(&barrier);
                let claim = scope.spawn(move || {
                    claim_barrier.wait();
                    claim_channel.claim_process_stop()
                });
                let reserve_channel = Arc::clone(&channel);
                let reserve_barrier = Arc::clone(&barrier);
                let reserve = scope.spawn(move || {
                    reserve_barrier.wait();
                    match reserve_channel.reserve_notice() {
                        Reservation::Acquired(sidecar) => {
                            Some(reserve_channel.finish_acquired(sidecar))
                        }
                        Reservation::NoSession => None,
                        Reservation::Dead => panic!("an open channel must not be dead"),
                    }
                });
                barrier.wait();
                let claimed = claim.join().expect("claim thread");
                let active = reserve.join().expect("reserve thread");
                (claimed, active)
            });

            assert!(
                !(claimed && active.is_some()),
                "claim_process_stop and reserve_notice overlapped"
            );
            if claimed {
                assert!(
                    active.is_none(),
                    "a successful claim must pair with NoSession"
                );
            }
            if active.is_some() {
                assert!(!claimed, "an Acquired notice must pair with a false claim");
            }

            if claimed {
                channel.release_process_stop_claim();
            }
            drop(active);
            assert_eq!(channel.data().in_flight, 0);
        }
    }

    #[test]
    fn process_stop_close_never_runs_with_an_acquired_notice() {
        let channel = Arc::new(Channel::new());
        let client = Arc::new(FakeSidecarClient::new());
        channel.install(client.clone(), plan(None));

        let sidecar = match channel.reserve_notice() {
            Reservation::Acquired(sidecar) => sidecar,
            _ => panic!("an open channel must acquire"),
        };
        let active = channel.finish_acquired(sidecar);
        assert!(
            !channel.claim_process_stop(),
            "a channel with a notice in flight must not be claimed"
        );
        drop(active);
        assert_eq!(channel.data().in_flight, 0);

        assert!(channel.claim_process_stop());
        assert!(matches!(channel.reserve_notice(), Reservation::NoSession));

        channel.close_for_process_stop();
        assert!(matches!(&channel.data().state, ChannelState::IdleClosed));
        assert_eq!(client.shutdown_count(), 1);
    }

    #[test]
    fn reservation_outcomes_distinguish_dead_host_only_and_idle_closed() {
        let host_only = Arc::new(Channel::new());
        assert!(matches!(host_only.reserve_notice(), Reservation::NoSession));

        let idle = idle_closed(None);
        assert!(matches!(idle.reserve_notice(), Reservation::NoSession));

        let dead = Arc::new(Channel::new());
        dead.data().state = ChannelState::Dead;
        assert!(matches!(dead.reserve_notice(), Reservation::Dead));
    }
}
