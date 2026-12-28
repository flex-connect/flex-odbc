//! The application session surface and the per-channel session state.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use flex_odbc_proto::{Request, Response};
use tokio::sync::Notify;

/// The reply to one routed envelope. `close` marks a routed `free_env`.
pub struct SessionReply {
    /// The envelope to send back to the client.
    pub response: Response,
    /// Whether the session should close after this reply.
    pub close: bool,
}

/// A cooperative cancellation token for one in-flight call.
///
/// The SDK creates one token per call and trips it when a `CancelRequest`
/// targets that call. A handler that scans rows clones the token into its work
/// and checks [`CancelToken::is_cancelled`] between rows, so a cancel stops the
/// scan before it finishes. A handler that keeps no token keeps today's
/// behavior: the transport still answers the original call with `HY008` and
/// discards the late reply.
#[derive(Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Whether the call this token belongs to was cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

/// The application's per-channel state.
pub trait SessionHandler: Send + 'static {
    /// Route one envelope with its call's cancellation token. Must echo the
    /// request id. A handler that scans rows clones the token into its work and
    /// checks [`CancelToken::is_cancelled`] between rows; one that cannot
    /// interrupt ignores it and the transport still answers the original call
    /// with `HY008`.
    fn call(&mut self, request: Request, token: CancelToken) -> SessionReply;

    /// Connections under this session that are currently connected. The idle
    /// watcher treats a nonzero count as activity. The default reports none.
    fn connected_count(&self) -> usize {
        0
    }

    /// Channel closed, idle-closed, or after a `close` reply. Runs once.
    fn close(&mut self) {}
}

/// Creates one application session per accepted channel. Sessions are never
/// shared across channels and there is no pooling.
pub trait SessionFactory: Send + Sync + 'static {
    /// The per-channel handler this factory creates.
    type Session: SessionHandler;

    /// The error is logged to stderr and rejects the connection; it never
    /// reaches a client as data.
    fn create(&self) -> Result<Self::Session, String>;
}

/// The result of one blocking handler call.
pub(crate) enum CallOutcome {
    Reply(Box<SessionReply>),
    Closed,
    Panicked,
}

/// State shared by the service, the blocking handler task, the idle watcher,
/// and the connection cleanup.
pub(crate) struct SessionSlot {
    handler: Mutex<Option<Box<dyn SessionHandler>>>,
    closed: AtomicBool,
    in_flight: Mutex<InFlightState>,
    last_activity: Mutex<Instant>,
    /// The handler's connected-connection count, refreshed after every call so
    /// the idle watcher never locks the handler.
    connected: AtomicUsize,
    /// Wakes the idle watcher when a call starts or finishes or the connected
    /// count changes, so it sleeps until the relevant deadline instead of
    /// polling.
    activity: Notify,
    /// Whether a hello has already been accepted on this channel.
    hello_started: AtomicBool,
    /// The listener-wide session launcher, when the session is created lazily
    /// on the first authorized call.
    launcher: Option<Arc<SessionLauncher>>,
    /// Whether this slot holds a live-session slot in the launcher.
    created: AtomicBool,
    /// Whether this slot holds a listener-wide pre-auth slot. Released on the
    /// first authorized call or on close, exactly once.
    pre_auth: AtomicBool,
}

/// Why the channel's session could not be created.
pub(crate) enum EnsureSessionError {
    /// The channel is already closed.
    Closed,
    /// The listener's live-session cap is reached.
    OverCap,
    /// The application's session factory failed.
    CreateFailed,
}

/// Creates sessions lazily for accepted channels and enforces the listener's
/// live-session cap. Shared by every connection of one listener.
pub(crate) struct SessionLauncher {
    factory: Arc<dyn DynSessionFactory>,
    live: Arc<AtomicUsize>,
    pre_auth: Arc<AtomicUsize>,
    max_connections: usize,
}

impl SessionLauncher {
    pub(crate) fn new(
        factory: Arc<dyn DynSessionFactory>,
        live: Arc<AtomicUsize>,
        max_connections: usize,
    ) -> Self {
        Self {
            factory,
            live,
            pre_auth: Arc::new(AtomicUsize::new(0)),
            max_connections,
        }
    }

    pub(crate) fn live_count(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }

    /// Reserve one pre-auth connection slot at the listener, or fail when the
    /// cap is reached. `0` means unlimited.
    pub(crate) fn reserve_pre_auth(&self) -> bool {
        if self.max_connections == 0 {
            self.pre_auth.fetch_add(1, Ordering::SeqCst);
            return true;
        }
        loop {
            let current = self.pre_auth.load(Ordering::SeqCst);
            if current >= self.max_connections {
                return false;
            }
            if self
                .pre_auth
                .compare_exchange(current, current + 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return true;
            }
        }
    }

    fn release_pre_auth(&self) {
        self.pre_auth.fetch_sub(1, Ordering::SeqCst);
    }

    /// Reserve one live-session slot, or fail when the cap is reached. `0`
    /// means unlimited.
    fn reserve(&self) -> Result<(), ()> {
        if self.max_connections == 0 {
            self.live.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        loop {
            let current = self.live.load(Ordering::SeqCst);
            if current >= self.max_connections {
                return Err(());
            }
            if self
                .live
                .compare_exchange(current, current + 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    fn release(&self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The channel's in-flight calls and whether an idle close has claimed the
/// slot. Both live under one lock so a call cannot start between the reaper's
/// decision and its close signal.
struct InFlightState {
    calls: HashMap<u64, InFlightCall>,
    closing: bool,
}

/// One dispatched call's cancellation handles: the async signal the service
/// races against the blocking call and the token the handler observes.
struct InFlightCall {
    /// The signal to the service's `select!`. Taken by a cancel; the entry
    /// itself stays until the handler returns so the data slot stays busy.
    signal: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    token: CancelToken,
    /// Whether this call counts toward the one-data-request-in-flight rule.
    /// A hello is a handshake and the teardown notices are not data requests
    /// (ADR 0002 decision 4), so those are exempt.
    data: bool,
}

/// Why a call could not begin.
pub(crate) enum BeginCallError {
    /// The same request id is already in flight.
    DuplicateId,
    /// A data request is already in flight; only one may run per session.
    Busy,
    /// The idle reaper has claimed the channel for closing.
    Closing,
}

impl SessionSlot {
    #[cfg(test)]
    pub(crate) fn new(handler: Box<dyn SessionHandler>) -> Self {
        Self {
            handler: Mutex::new(Some(handler)),
            closed: AtomicBool::new(false),
            in_flight: Mutex::new(InFlightState {
                calls: HashMap::new(),
                closing: false,
            }),
            last_activity: Mutex::new(Instant::now()),
            connected: AtomicUsize::new(0),
            activity: Notify::new(),
            hello_started: AtomicBool::new(false),
            launcher: None,
            created: AtomicBool::new(false),
            pre_auth: AtomicBool::new(false),
        }
    }

    /// A channel whose application session is created on its first authorized
    /// call.
    pub(crate) fn lazy(launcher: Arc<SessionLauncher>) -> Self {
        Self {
            handler: Mutex::new(None),
            closed: AtomicBool::new(false),
            in_flight: Mutex::new(InFlightState {
                calls: HashMap::new(),
                closing: false,
            }),
            last_activity: Mutex::new(Instant::now()),
            connected: AtomicUsize::new(0),
            activity: Notify::new(),
            hello_started: AtomicBool::new(false),
            launcher: Some(launcher),
            created: AtomicBool::new(false),
            pre_auth: AtomicBool::new(true),
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Whether the idle reaper has claimed the channel for closing.
    fn is_closing(&self) -> bool {
        lock(&self.in_flight).closing
    }

    /// Create the channel's application session on the first authorized call.
    /// The live-session cap is checked before `create_session` runs.
    pub(crate) fn ensure_session(&self) -> Result<(), EnsureSessionError> {
        self.release_pre_auth();
        if self.is_closed() || self.is_closing() {
            return Err(EnsureSessionError::Closed);
        }
        // Fast path: once the session exists, do not take the handler mutex.
        // A call in flight holds it for the handler's whole duration, and a
        // concurrent cancel or second request must reach the in-flight checks
        // instead of blocking behind the running handler.
        if self.created.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut guard = lock(&self.handler);
        if guard.is_some() {
            return Ok(());
        }
        if self.is_closed() || self.is_closing() {
            return Err(EnsureSessionError::Closed);
        }
        let Some(launcher) = &self.launcher else {
            return Err(EnsureSessionError::Closed);
        };
        launcher
            .reserve()
            .map_err(|()| EnsureSessionError::OverCap)?;
        match launcher.factory.create_session() {
            Ok(session) => {
                if self.is_closed() {
                    drop(guard);
                    launcher.release();
                    let mut session = session;
                    session.close();
                    return Err(EnsureSessionError::Closed);
                }
                *guard = Some(session);
                self.created.store(true, Ordering::Release);
                Ok(())
            }
            Err(error) => {
                launcher.release();
                eprintln!("flex-odbc-server: session creation failed: {error}");
                Err(EnsureSessionError::CreateFailed)
            }
        }
    }

    /// Claim the channel's single hello slot. Returns `false` when a hello has
    /// already been accepted on this channel.
    pub(crate) fn begin_hello(&self) -> bool {
        !self.hello_started.swap(true, Ordering::AcqRel)
    }

    /// Record that a dispatched call started or finished.
    pub(crate) fn touch(&self) {
        *lock(&self.last_activity) = Instant::now();
        self.activity.notify_one();
    }

    /// A future that resolves on the next activity notification.
    pub(crate) fn activity_notified(&self) -> impl std::future::Future<Output = ()> + '_ {
        self.activity.notified()
    }

    #[cfg(test)]
    pub(crate) fn in_flight_count(&self) -> usize {
        lock(&self.in_flight).calls.len()
    }

    /// Claim the channel for an idle close when no call is in flight and the
    /// idle limit is reached. Once claimed, `begin_call` rejects new calls so
    /// the reaper never closes a session while a call is in flight.
    pub(crate) fn begin_idle_close(&self, timeout: Duration, connected_timeout: Duration) -> bool {
        let mut state = lock(&self.in_flight);
        if state.closing || !state.calls.is_empty() {
            return false;
        }
        let limit = if self.connected_count() > 0 {
            connected_timeout
        } else {
            timeout
        };
        if limit.is_zero() || self.time_since_activity() < limit {
            return false;
        }
        state.closing = true;
        true
    }

    /// The handler's connected-connection count as of the last completed call.
    pub(crate) fn connected_count(&self) -> usize {
        self.connected.load(Ordering::Acquire)
    }

    pub(crate) fn time_since_activity(&self) -> Duration {
        lock(&self.last_activity).elapsed()
    }

    /// Register an in-flight request id with its cancellation signal and token.
    /// The returned guard removes the entry when it is dropped. A duplicate
    /// in-flight id is rejected instead of overwriting the earlier entry, and a
    /// second data request is rejected while another data request is in flight.
    pub(crate) fn begin_call(
        self: &Arc<Self>,
        request_id: u64,
        data: bool,
    ) -> Result<(InFlightGuard, CancelSignal, CancelToken), BeginCallError> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let token = CancelToken::default();
        let mut state = lock(&self.in_flight);
        if state.closing {
            return Err(BeginCallError::Closing);
        }
        if state.calls.contains_key(&request_id) {
            return Err(BeginCallError::DuplicateId);
        }
        if data && state.calls.values().any(|call| call.data) {
            return Err(BeginCallError::Busy);
        }
        state.calls.insert(
            request_id,
            InFlightCall {
                signal: Mutex::new(Some(sender)),
                token: token.clone(),
                data,
            },
        );
        Ok((
            InFlightGuard {
                slot: Arc::clone(self),
                request_id,
            },
            CancelSignal { receiver },
            token,
        ))
    }

    /// Trip the in-flight target's cancellation token and fire its signal.
    /// Returns whether the target was still in flight.
    ///
    /// The entry stays registered until the handler really returns, so a data
    /// request sent while the abandoned handler still runs is rejected rather
    /// than queueing on the handler mutex.
    pub(crate) fn cancel(&self, target_request_id: u64) -> bool {
        let state = lock(&self.in_flight);
        let Some(call) = state.calls.get(&target_request_id) else {
            return false;
        };
        call.token.cancel();
        if let Some(sender) = lock(&call.signal).take() {
            sender.send(()).unwrap_or(());
        }
        true
    }

    /// Run one handler call on the blocking thread. A panic is contained and
    /// leaves the session usable.
    pub(crate) fn run_call(&self, request: Request, token: CancelToken) -> CallOutcome {
        if self.is_closed() {
            return CallOutcome::Closed;
        }

        let mut guard = lock(&self.handler);
        if self.is_closed() {
            return CallOutcome::Closed;
        }
        let Some(session) = guard.as_mut() else {
            return CallOutcome::Closed;
        };

        match catch_unwind(AssertUnwindSafe(|| session.call(request, token))) {
            Ok(reply) => {
                self.connected
                    .store(session.connected_count(), Ordering::Release);
                if reply.close {
                    let Some(mut session) = guard.take() else {
                        unreachable!("the session is still present");
                    };
                    self.closed.store(true, Ordering::Release);
                    session.close();
                }
                CallOutcome::Reply(Box::new(reply))
            }
            Err(_) => {
                eprintln!("flex-odbc-server: sidecar handler panicked");
                CallOutcome::Panicked
            }
        }
    }

    /// Run the session's cleanup exactly once, whichever trigger arrives
    /// first: a close reply, the channel ending, an idle close, or shutdown.
    pub(crate) fn close_once(&self) {
        let first = !self.closed.swap(true, Ordering::AcqRel);
        if first {
            let mut guard = lock(&self.handler);
            if let Some(mut session) = guard.take() {
                session.close();
            }
        }
        self.release_pre_auth();
        self.release_live();
    }

    /// Release the listener's pre-auth slot once, when the first authorized
    /// call is handled or the channel closes.
    fn release_pre_auth(&self) {
        if self.pre_auth.swap(false, Ordering::AcqRel)
            && let Some(launcher) = &self.launcher
        {
            launcher.release_pre_auth();
        }
    }

    /// Release the listener's live-session slot once, when the session was
    /// created.
    fn release_live(&self) {
        if self.created.swap(false, Ordering::AcqRel)
            && let Some(launcher) = &self.launcher
        {
            launcher.release();
        }
    }
}

/// The cancellation receiver one call races against its handler.
pub(crate) struct CancelSignal {
    receiver: tokio::sync::oneshot::Receiver<()>,
}

impl CancelSignal {
    pub(crate) async fn cancelled(self) {
        // A `cancel` sends on the channel; the normal completion path only
        // drops the sender (after releasing the data slot). A dropped sender
        // means the handler finished, not that the call was cancelled, so stay
        // pending and let the result branch win.
        if self.receiver.await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Removes a call's in-flight entry on drop, including a dropped RPC.
///
/// Owned so it can move into the blocking handler task: the entry (and the
/// busy data slot) lives until the handler really returns, even after the
/// transport already answered the client `HY008`.
pub(crate) struct InFlightGuard {
    slot: Arc<SessionSlot>,
    request_id: u64,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        // Remove the entry under the lock, then drop it after the lock is
        // released: dropping it drops the call's signal sender, which wakes the
        // service's `select!`. That wakeup must not run with the in-flight lock
        // held.
        let removed = lock(&self.slot.in_flight).calls.remove(&self.request_id);
        drop(removed);
        self.slot.activity.notify_one();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The object-safe adapter the accept loop uses to create sessions.
pub(crate) trait DynSessionFactory: Send + Sync {
    fn create_session(&self) -> Result<Box<dyn SessionHandler>, String>;
}

impl<F: SessionFactory> DynSessionFactory for F {
    fn create_session(&self) -> Result<Box<dyn SessionHandler>, String> {
        <F as SessionFactory>::create(self)
            .map(|session| Box::new(session) as Box<dyn SessionHandler>)
    }
}
