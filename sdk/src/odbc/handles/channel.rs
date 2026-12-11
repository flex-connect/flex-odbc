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

use crate::sidecar::Sidecar;
use crate::transport::GrpcClientPlan;

use super::lock;

/// Why a caller could not use the channel without reopening it.
pub(super) enum Reopen {
    /// The channel is open; a request slot is already reserved.
    Acquired(Arc<Sidecar>),
    /// The channel was idle-closed; the caller owns the reopen.
    Plan(GrpcClientPlan),
    /// No reopen is possible: host-only, dead, or the environment is stopping.
    Closed,
}

/// A reserved in-flight slot on the channel.
///
/// Dropping it records the request's completion so the idle clock restarts and
/// a waiting close re-evaluates.
pub(super) struct Active {
    channel: Arc<Channel>,
    pub(super) sidecar: Arc<Sidecar>,
}

impl Drop for Active {
    fn drop(&mut self) {
        self.channel.complete();
    }
}

enum ChannelState {
    /// No plan was ever installed (a configuration failure).
    HostOnly,
    Open(Arc<Sidecar>),
    /// Closed by the idle thread and reopenable with the retained plan.
    IdleClosed,
    /// Terminated by a transport failure, free, or shutdown.
    Dead,
}

struct ChannelData {
    state: ChannelState,
    plan: Option<GrpcClientPlan>,
    /// `Some` closes an idle channel; `None` (the value `0`) disables it.
    idle_timeout: Option<Duration>,
    /// Requests holding a reserved slot (data, cancel, or auth refresh).
    in_flight: usize,
    /// Connections currently reporting `connected`.
    connected: usize,
    last_complete: Instant,
    reopening: bool,
    stopping: bool,
}

/// The single channel and lifecycle state of one ODBC environment.
pub(super) struct Channel {
    data: Mutex<ChannelData>,
    changed: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Channel {
    pub(super) fn new() -> Self {
        Self {
            data: Mutex::new(ChannelData {
                state: ChannelState::HostOnly,
                plan: None,
                idle_timeout: None,
                in_flight: 0,
                connected: 0,
                last_complete: Instant::now(),
                reopening: false,
                stopping: false,
            }),
            changed: Condvar::new(),
            thread: Mutex::new(None),
        }
    }

    fn data(&self) -> MutexGuard<'_, ChannelData> {
        lock(&self.data)
    }

    /// Install a freshly established channel and arm the idle thread.
    pub(super) fn install(self: &Arc<Self>, sidecar: Arc<Sidecar>, plan: GrpcClientPlan) {
        let idle_timeout = plan.idle_timeout;
        {
            let mut data = self.data();
            data.state = ChannelState::Open(sidecar);
            data.plan = Some(plan);
            data.idle_timeout = idle_timeout;
            data.last_complete = Instant::now();
            data.reopening = false;
            self.changed.notify_all();
        }
        self.ensure_thread();
    }

    /// Reserve an in-flight slot on the open channel, without reopening.
    pub(super) fn reserve(&self) -> Option<Arc<Sidecar>> {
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
    /// without holding the state lock; it never waits behind an RPC.
    pub(super) fn begin_reopen(&self) -> Reopen {
        let mut data = self.data();
        loop {
            if data.stopping {
                return Reopen::Closed;
            }
            if let ChannelState::Open(sidecar) = &data.state {
                let sidecar = Arc::clone(sidecar);
                data.in_flight += 1;
                return Reopen::Acquired(sidecar);
            }
            if matches!(&data.state, ChannelState::IdleClosed) {
                if data.reopening {
                    data = self
                        .changed
                        .wait(data)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    continue;
                }
                let Some(plan) = data.plan.clone() else {
                    return Reopen::Closed;
                };
                data.reopening = true;
                return Reopen::Plan(plan);
            }
            return Reopen::Closed;
        }
    }

    /// Install the reopened channel and reserve the caller's request slot.
    ///
    /// Returns `None` when a concurrent stop claimed the channel while the
    /// reopen ran; the freshly established sidecar is shut down instead of
    /// being installed, so `SQLFreeHandle(ENV)` cannot leave an open channel
    /// behind.
    pub(super) fn finish_reopen(self: &Arc<Self>, sidecar: Arc<Sidecar>) -> Option<Active> {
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
            self.changed.notify_all();
        }
        self.ensure_thread();
        Some(Active {
            channel: Arc::clone(self),
            sidecar,
        })
    }

    /// Reserve the already-open channel for a reopen claimant that won a race.
    pub(super) fn finish_acquired(self: &Arc<Self>, sidecar: Arc<Sidecar>) -> Active {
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
        let mut data = self.data();
        data.in_flight = data.in_flight.saturating_sub(1);
        data.last_complete = Instant::now();
        self.changed.notify_all();
    }

    pub(super) fn connection_connected(&self) {
        let mut data = self.data();
        data.connected += 1;
        self.changed.notify_all();
    }

    pub(super) fn connection_disconnected(&self) {
        let mut data = self.data();
        data.connected = data.connected.saturating_sub(1);
        self.changed.notify_all();
    }

    /// The installed sidecar, if the channel is open.
    pub(super) fn sidecar(&self) -> Option<Arc<Sidecar>> {
        match &self.data().state {
            ChannelState::Open(sidecar) => Some(Arc::clone(sidecar)),
            _ => None,
        }
    }

    /// Stop and join the idle thread, then take an open sidecar.
    ///
    /// An idle-closed channel yields `None`: it already sent nothing to the
    /// sidecar and its server session is gone.
    pub(super) fn stop_and_take(&self) -> Option<Arc<Sidecar>> {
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
            let _ = handle.join();
        }
    }

    fn ensure_thread(self: &Arc<Self>) {
        {
            let data = self.data();
            if data.stopping || data.idle_timeout.is_none() {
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
            .spawn(move || idle_loop(weak))
        {
            Ok(spawned) => *handle = Some(spawned),
            Err(error) => eprintln!("flex-odbc: could not start the idle timer: {error}"),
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
fn idle_loop(channel: Weak<Channel>) {
    loop {
        let Some(channel) = channel.upgrade() else {
            return;
        };
        let mut data = channel.data();
        if data.stopping {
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
            data = channel
                .changed
                .wait(data)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            continue;
        };
        let now = Instant::now();
        if now < deadline {
            let wait = deadline - now;
            let _ = channel
                .changed
                .wait_timeout(data, wait)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
    use super::*;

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
}
