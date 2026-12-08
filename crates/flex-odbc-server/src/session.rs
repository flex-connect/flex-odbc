//! The application session surface and the per-channel session state.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use flex_odbc_proto::{Request, Response};

/// The reply to one routed envelope. `close` marks a routed `free_env`.
pub struct SessionReply {
    pub response: Response,
    pub close: bool,
}

/// The application's per-channel state.
pub trait SessionHandler: Send + 'static {
    /// Route one envelope. Must echo the request id.
    fn call(&mut self, request: Request) -> SessionReply;

    /// Channel closed, idle-closed, or after a `close` reply. Runs once.
    fn close(&mut self) {}
}

/// Creates one application session per accepted channel. Sessions are never
/// shared across channels and there is no pooling.
pub trait SessionFactory: Send + Sync + 'static {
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
    in_flight: Mutex<HashMap<u64, tokio::sync::oneshot::Sender<()>>>,
    last_activity: Mutex<Instant>,
}

impl SessionSlot {
    pub(crate) fn new(handler: Box<dyn SessionHandler>) -> Self {
        Self {
            handler: Mutex::new(Some(handler)),
            closed: AtomicBool::new(false),
            in_flight: Mutex::new(HashMap::new()),
            last_activity: Mutex::new(Instant::now()),
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Record that a dispatched call started or finished.
    pub(crate) fn touch(&self) {
        *lock(&self.last_activity) = Instant::now();
    }

    pub(crate) fn in_flight_count(&self) -> usize {
        lock(&self.in_flight).len()
    }

    pub(crate) fn time_since_activity(&self) -> Duration {
        lock(&self.last_activity).elapsed()
    }

    /// Register an in-flight request id and its cancellation signal. The
    /// returned guard removes the entry when it is dropped. A duplicate
    /// in-flight id is rejected instead of overwriting the earlier entry.
    pub(crate) fn begin_call(&self, request_id: u64) -> Option<(InFlightGuard<'_>, CancelSignal)> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let mut in_flight = lock(&self.in_flight);
        if in_flight.contains_key(&request_id) {
            return None;
        }
        in_flight.insert(request_id, sender);
        Some((
            InFlightGuard {
                slot: self,
                request_id,
            },
            CancelSignal { receiver },
        ))
    }

    /// Fire the in-flight target's cancellation signal. Returns whether the
    /// target was still in flight.
    pub(crate) fn cancel(&self, target_request_id: u64) -> bool {
        match lock(&self.in_flight).remove(&target_request_id) {
            Some(sender) => {
                let _ = sender.send(());
                true
            }
            None => false,
        }
    }

    /// Run one handler call on the blocking thread. A panic is contained and
    /// leaves the session usable.
    pub(crate) fn run_call(&self, request: Request) -> CallOutcome {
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

        match catch_unwind(AssertUnwindSafe(|| session.call(request))) {
            Ok(reply) => {
                if reply.close {
                    let mut session = guard.take().expect("the session is still present");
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
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let mut guard = lock(&self.handler);
        if let Some(mut session) = guard.take() {
            session.close();
        }
    }
}

/// The cancellation receiver one call races against its handler.
pub(crate) struct CancelSignal {
    receiver: tokio::sync::oneshot::Receiver<()>,
}

impl CancelSignal {
    pub(crate) async fn cancelled(self) {
        let _ = self.receiver.await;
    }
}

/// Removes a call's in-flight entry on drop, including a dropped RPC.
pub(crate) struct InFlightGuard<'a> {
    slot: &'a SessionSlot,
    request_id: u64,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        lock(&self.slot.in_flight).remove(&self.request_id);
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
