//! Transport-agnostic request/response dispatch.
//!
//! A [`Session`] is the protocol half of a sidecar connection: it holds the
//! pending waiters, the one-data and one-cancel round-trip slots, the in-flight
//! record cancel reads, request-id routing, the `supports_cancel` capability,
//! and the per-request deadline. Transport supervision (connect, threads,
//! abort) lives in [`crate::sidecar`], which shares a `Session` with its reader
//! and writer threads.
//!
//! ## Dispatch
//!
//! One data request is outstanding per session at a time. Responses are
//! routed by `request_id`; a response whose id has no waiter is dropped,
//! because its request already gave up and calls may complete out of order.
//!
//! ## Cancellation
//!
//! Cancellation is capability-negotiated. A cancel frame is written only when
//! the sidecar advertised `supports_cancel` and the target matches the in-flight
//! record, out of band without taking the data round-trip slot. At most one
//! cancel control request is outstanding; a concurrent cancel is advisory
//! success and writes no frame (ADR 0002 decision 4).
//!
//! ## Deadlines
//!
//! Each request carries its own deadline, derived from the ODBC attribute that
//! governs the operation (`None` waits without a deadline). A cancel
//! acknowledgement waits under the deadline of the operation it targets. A
//! missed deadline cancels only that request and keeps the session usable
//! (ADR 0007 §3).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use flex_odbc_proto::{Diagnostic, Response, request, response};

use crate::error::IpcError;
use crate::ipc::PROTOCOL_VERSION;
use crate::sidecar::SidecarCapabilities;
use crate::sync::{CondvarExt, MutexExt};

type Waiter = Sender<Result<Response, IpcError>>;

/// Responses awaiting their waiter, keyed by the request id they answer.
type Pending = Mutex<HashMap<u64, Waiter>>;

/// The data request occupying the round-trip slot, readable by cancel without
/// taking that slot (ADR 0002 decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InFlight {
    pub(crate) request_id: u64,
    pub(crate) connection_id: Option<u64>,
    pub(crate) statement_id: Option<u64>,
    /// The absolute instant this request waits under. A cancel acknowledgement
    /// of this request waits under the same instant, so its remaining duration
    /// is computed when the cancel runs, not when the request was queued.
    pub(crate) deadline: Option<Instant>,
}

impl InFlight {
    /// Record the target a request addresses, if any.
    pub(crate) fn from_body(
        request_id: u64,
        body: &request::Body,
        deadline: Option<Instant>,
    ) -> Self {
        let (connection_id, statement_id) = match body {
            request::Body::Connect(request) => (Some(request.connection_id), None),
            request::Body::BrowseConnect(request) => (Some(request.connection_id), None),
            request::Body::Disconnect(request) => (Some(request.connection_id), None),
            request::Body::FreeConnect(request) => (Some(request.connection_id), None),
            request::Body::GetInfo(request) => (Some(request.connection_id), None),
            request::Body::Enumerate(request) => (Some(request.connection_id), None),
            request::Body::EndTran(request) => (Some(request.connection_id), None),
            request::Body::AuthConfig(request) => (Some(request.connection_id), None),
            request::Body::RefreshAuth(request) => (Some(request.connection_id), None),
            request::Body::Prepare(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Execute(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::ExecDirect(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Fetch(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::FreeStmt(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::FreeCursor(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::MoreResults(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::SetPos(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Bulk(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetTables(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetColumns(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetPrimaryKeys(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetStatistics(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetSpecialColumns(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetTypeInfo(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetProcedures(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetProcedureColumns(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetTablePrivileges(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetColumnPrivileges(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetForeignKeys(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::DescribeParam(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::SetAttribute(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::GetAttribute(request) => {
                (Some(request.connection_id), Some(request.statement_id))
            }
            request::Body::Hello(_)
            | request::Body::AllocEnv(_)
            | request::Body::FreeEnv(_)
            | request::Body::SetEnvAttr(_)
            | request::Body::AllocConnect(_)
            | request::Body::Cancel(_) => (None, None),
        };
        Self {
            request_id,
            connection_id,
            statement_id,
            deadline,
        }
    }

    /// Whether `target` names this request. A connection target matches any
    /// request on that connection; a statement target needs both ids.
    fn matches(self, target: CancelTarget) -> bool {
        match target {
            CancelTarget::Connection(connection_id) => self.connection_id == Some(connection_id),
            CancelTarget::Statement {
                connection_id,
                statement_id,
            } => {
                self.connection_id == Some(connection_id) && self.statement_id == Some(statement_id)
            }
        }
    }

    /// The handle a cancel would target for this request, if it names one.
    pub(crate) fn target(self) -> Option<CancelTarget> {
        match (self.connection_id, self.statement_id) {
            (Some(connection_id), Some(statement_id)) => Some(CancelTarget::Statement {
                connection_id,
                statement_id,
            }),
            (Some(connection_id), None) => Some(CancelTarget::Connection(connection_id)),
            (None, _) => None,
        }
    }
}

/// A table of requests queued for a data round-trip slot, trip-able by cancel.
///
/// The sidecar session owns one for requests that have reached its request
/// path; an environment session owns one for requests still waiting for an
/// idle-closed channel to reopen.
#[derive(Clone)]
pub(crate) struct QueuedRequests {
    entries: Arc<Mutex<Vec<QueuedEntry>>>,
    next_id: Arc<AtomicU64>,
}

impl QueuedRequests {
    pub(crate) fn new() -> Self {
        Self {
            entries: Arc::new(Mutex::new(Vec::new())),
            next_id: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Register a queued marker and return its guard.
    pub(crate) fn enqueue(&self, target: CancelTarget) -> QueuedRequest {
        self.enqueue_with(target, Arc::new(AtomicBool::new(false)))
    }

    /// Register a queued marker sharing an existing cancellation flag, so a
    /// marker can span a channel reopen and a sidecar handoff.
    pub(crate) fn enqueue_with(
        &self,
        target: CancelTarget,
        cancelled: Arc<AtomicBool>,
    ) -> QueuedRequest {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        lock(&self.entries).push(QueuedEntry {
            id,
            target,
            cancelled: Arc::clone(&cancelled),
        });
        QueuedRequest {
            requests: self.clone(),
            id,
            cancelled,
        }
    }

    /// Trip every queued request `target` names; report whether any matched.
    ///
    /// A connection target matches any request on that connection, including a
    /// connection-scope attribute request whose statement id is `0`, as
    /// [`InFlight::matches`] does; a statement target needs both ids.
    pub(crate) fn cancel(&self, target: CancelTarget) -> bool {
        let flags = self.matched_flags(target);
        let matched = !flags.is_empty();
        for flag in flags {
            flag.store(true, Ordering::Release);
        }
        matched
    }

    /// The cancellation flags of every queued request `target` names.
    ///
    /// The entries lock is released before the caller stores the flags, so a
    /// caller can take another lock (the slot state) without a lock-order
    /// cycle.
    fn matched_flags(&self, target: CancelTarget) -> Vec<Arc<AtomicBool>> {
        let entries = lock(&self.entries);
        entries
            .iter()
            .filter(|entry| target_matches(target, entry.target))
            .map(|entry| Arc::clone(&entry.cancelled))
            .collect()
    }

    /// Remove a queued request's marker once it holds the slot or gave up.
    fn dequeue(&self, id: u64) {
        lock(&self.entries).retain(|entry| entry.id != id);
    }
}

/// A data request queued for the environment's round-trip slot.
///
/// Cancellation can trip this marker before the request runs, so a queued call
/// returns `HY008` without writing its frame. The marker is registered before
/// the slot wait and dropped once the request holds the slot and publishes its
/// in-flight record, or when it gives up.
pub(crate) struct QueuedRequest {
    requests: QueuedRequests,
    id: u64,
    cancelled: Arc<AtomicBool>,
}

impl QueuedRequest {
    /// Whether a cancel already targeted this queued request.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// The cancellation flag this marker shares with other registrations.
    pub(crate) fn shared_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    /// Borrow the cancellation flag for a slot wait.
    pub(crate) fn flag(&self) -> &AtomicBool {
        &self.cancelled
    }
}

impl Drop for QueuedRequest {
    fn drop(&mut self) {
        self.requests.dequeue(self.id);
    }
}

/// One entry in a queued-request table.
struct QueuedEntry {
    id: u64,
    target: CancelTarget,
    cancelled: Arc<AtomicBool>,
}

/// Whether the queued request addressing `queued` is named by `target`.
///
/// A connection target matches any request on that connection; a statement
/// target needs both ids.
fn target_matches(target: CancelTarget, queued: CancelTarget) -> bool {
    match target {
        CancelTarget::Connection(connection_id) => match queued {
            CancelTarget::Connection(id)
            | CancelTarget::Statement {
                connection_id: id, ..
            } => id == connection_id,
        },
        CancelTarget::Statement {
            connection_id,
            statement_id,
        } => matches!(
            queued,
            CancelTarget::Statement {
                connection_id: queued_connection_id,
                statement_id: queued_statement_id,
            } if queued_connection_id == connection_id && queued_statement_id == statement_id
        ),
    }
}

/// The handle cancellation is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelTarget {
    /// `SQLCancelHandle(SQL_HANDLE_DBC, ...)`: the in-flight request for a
    /// connection.
    Connection(u64),
    /// `SQLCancel` / `SQLCancelHandle(SQL_HANDLE_STMT, ...)`: the in-flight
    /// request for a statement.
    Statement {
        connection_id: u64,
        statement_id: u64,
    },
}

/// The result of a cancel attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelOutcome {
    /// Nothing targets the handle; success without writing a frame.
    NoOperation,
    /// The sidecar acknowledged the cancel request.
    Accepted,
    /// An operation is in flight but the sidecar did not advertise support.
    Unsupported,
    /// The sidecar answered but did not report success. `sql_state` is the
    /// server's state verbatim, which may be empty; the ODBC layer defaults it.
    Rejected {
        sql_state: String,
        message: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The transport closed or the acknowledgement missed its deadline.
    Transport,
}

/// What a cancel call does after reading the in-flight record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CancelPlan {
    /// Report success without writing a frame.
    NoOperation,
    /// An operation is in flight but the sidecar cannot cancel it.
    Unsupported,
    /// Write a `CancelRequest` for this request id under its deadline.
    Send {
        target_request_id: u64,
        deadline: Option<Instant>,
    },
}

pub(crate) fn plan_cancel(
    in_flight: Option<InFlight>,
    target: CancelTarget,
    supports_cancel: bool,
) -> CancelPlan {
    let Some(record) = in_flight else {
        return CancelPlan::NoOperation;
    };
    if !record.matches(target) {
        return CancelPlan::NoOperation;
    }
    if !supports_cancel {
        return CancelPlan::Unsupported;
    }
    match target {
        CancelTarget::Statement { .. } | CancelTarget::Connection(_) => CancelPlan::Send {
            target_request_id: record.request_id,
            deadline: record.deadline,
        },
    }
}

/// The environment's one data round-trip slot.
///
/// Waiters take a ticket and are served in order, so a bounded wait is fair: a
/// caller that arrives later cannot steal the slot from an earlier waiter.
struct Slot {
    state: Mutex<SlotState>,
    available: Condvar,
}

struct SlotState {
    busy: bool,
    next_ticket: u64,
    waiters: VecDeque<u64>,
}

impl Slot {
    fn new() -> Self {
        Self {
            state: Mutex::new(SlotState {
                busy: false,
                next_ticket: 0,
                waiters: VecDeque::new(),
            }),
            available: Condvar::new(),
        }
    }

    /// Wait in ticket order until the slot is free.
    #[cfg(test)]
    fn acquire(&self) -> SlotGuard<'_> {
        let mut state = lock(&self.state);
        let ticket = self.push_ticket(&mut state);
        loop {
            if self.claim(&mut state, ticket) {
                return SlotGuard { slot: self };
            }
            state = self.available.wait_recover(state);
        }
    }

    /// Wait in ticket order until the slot is free or `deadline` passes.
    ///
    /// `None` waits without a deadline until the slot is free or the waiter is
    /// cancelled. `budget` is the time left when this bounded wait starts,
    /// reported in the expiry's timeout diagnostic. It is not recomputed at
    /// expiry, so the message names the wait the caller entered rather than the
    /// leftover.
    fn acquire_until(
        &self,
        deadline: Option<Instant>,
        budget: Duration,
        cancelled: Option<&AtomicBool>,
    ) -> Result<SlotGuard<'_>, IpcError> {
        let mut state = lock(&self.state);
        let ticket = self.push_ticket(&mut state);
        loop {
            // Check cancellation while holding the slot state lock, before
            // claiming, so a tripped waiter never takes the slot. A cancel
            // stores the flag and notifies under this same lock, so the check
            // and the wait cannot miss the wakeup.
            if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                return Err(self.cancel_wait(&mut state, ticket));
            }
            if self.claim(&mut state, ticket) {
                return Ok(SlotGuard { slot: self });
            }
            match deadline {
                Some(deadline) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Err(self.abandon(&mut state, ticket, budget));
                    }
                    let (next, _timed_out) = self.available.wait_timeout_recover(state, remaining);
                    state = next;
                }
                None => {
                    state = self.available.wait_recover(state);
                }
            }
        }
    }

    /// Take the slot only when it is free and no ticket waiter is queued.
    fn try_acquire(&self) -> Option<SlotGuard<'_>> {
        let mut state = lock(&self.state);
        if state.busy || !state.waiters.is_empty() {
            return None;
        }
        state.busy = true;
        Some(SlotGuard { slot: self })
    }

    fn push_ticket(&self, state: &mut SlotState) -> u64 {
        let ticket = state.next_ticket;
        state.next_ticket += 1;
        state.waiters.push_back(ticket);
        ticket
    }

    /// Whether `ticket` is at the head of the queue and the slot is free. On
    /// success the ticket leaves the queue and the slot is marked busy.
    fn claim(&self, state: &mut SlotState, ticket: u64) -> bool {
        if state.busy || state.waiters.front() != Some(&ticket) {
            return false;
        }
        state.waiters.pop_front();
        state.busy = true;
        true
    }

    /// Drop `ticket` from the queue and report the expired deadline.
    ///
    /// `budget` is the time left when the bounded wait started, so the timeout
    /// diagnostic reports a meaningful period instead of zero.
    fn abandon(&self, state: &mut SlotState, ticket: u64, budget: Duration) -> IpcError {
        state.waiters.retain(|waiting| *waiting != ticket);
        self.available.notify_all();
        IpcError::Timeout {
            deadline_ms: u64::try_from(budget.as_millis()).unwrap_or(u64::MAX),
        }
    }

    /// Drop `ticket` from the queue and report cancellation.
    ///
    /// Mirrors [`Slot::abandon`], waking later ticket holders so a cancelled
    /// waiter does not starve them.
    fn cancel_wait(&self, state: &mut SlotState, ticket: u64) -> IpcError {
        state.waiters.retain(|waiting| *waiting != ticket);
        self.available.notify_all();
        IpcError::Cancelled
    }
}

/// Holds the data round-trip slot until dropped.
pub(crate) struct SlotGuard<'a> {
    slot: &'a Slot,
}

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.slot.state);
        state.busy = false;
        self.slot.available.notify_all();
    }
}

impl std::fmt::Debug for SlotGuard<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SlotGuard")
    }
}

/// The protocol state of one sidecar connection.
pub(crate) struct Session {
    pending: Pending,
    /// Set when the transport stops.
    dead: AtomicBool,
    /// One data request in flight per session (ADR 0002 decision 1 as amended
    /// by ADR 0034 decision 2).
    slot: Slot,
    /// Data requests waiting for `slot`, so a cancel can trip a queued one
    /// before it writes its frame.
    queued: QueuedRequests,
    /// The request currently occupying `slot`, readable by cancel without the
    /// slot (ADR 0002 decision 3). The reader clears it as soon as the response
    /// arrives.
    in_flight: Mutex<Option<InFlight>>,
    /// At most one cancel control request outstanding (ADR 0002 decision 4).
    cancel_slot: Mutex<()>,
    /// The capability bits the handshake reply advertised.
    capabilities: Mutex<SidecarCapabilities>,
    /// Set when a peer rejected the client's credentials. The fatal transport
    /// error is reported to the in-flight waiter as `Unauthenticated` instead
    /// of the generic closed-session error.
    auth_failed: AtomicBool,
}

impl Session {
    /// A session whose calls may complete out of order after a timeout, so a
    /// late response is dropped rather than misrouted.
    pub(crate) fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            dead: AtomicBool::new(false),
            slot: Slot::new(),
            queued: QueuedRequests::new(),
            in_flight: Mutex::new(None),
            cancel_slot: Mutex::new(()),
            capabilities: Mutex::new(SidecarCapabilities::default()),
            auth_failed: AtomicBool::new(false),
        }
    }

    /// Hold the data round-trip slot for the duration of a request.
    #[cfg(test)]
    pub(crate) fn request_slot(&self) -> SlotGuard<'_> {
        self.slot.acquire()
    }

    /// Take the data round-trip slot, waiting no later than `deadline`.
    ///
    /// `deadline` is the absolute instant computed once at the operation's
    /// entry, so a call queued behind another request's round trip cannot wait
    /// past the operation's own timeout; `None` waits without a deadline.
    /// `budget` is the time left when the operation entered this wait, reported
    /// by an expiry so the diagnostic names the configured period rather than
    /// zero. Expiry reports `IpcError::Timeout` so the entrypoint maps it to the
    /// operation's timeout SQLSTATE. A set `cancelled` flag wakes the waiter
    /// and reports `IpcError::Cancelled` promptly, without taking the slot.
    pub(crate) fn acquire_until(
        &self,
        deadline: Option<Instant>,
        budget: Duration,
        cancelled: Option<&AtomicBool>,
    ) -> Result<SlotGuard<'_>, IpcError> {
        self.slot.acquire_until(deadline, budget, cancelled)
    }

    /// Take the data round-trip slot without waiting.
    ///
    /// `None` means another request holds the slot. Notification-only teardown
    /// uses this and defers its frame rather than waiting behind a query.
    pub(crate) fn try_acquire(&self) -> Option<SlotGuard<'_>> {
        self.slot.try_acquire()
    }

    /// Register a data request that is waiting for the round-trip slot.
    ///
    /// The returned marker is tripped by [`Session::cancel_queued`] when a
    /// cancel targets the same handle before the request acquires the slot, so
    /// a queued call returns `HY008` without sending its frame (ADR 0002
    /// decision 4).
    pub(crate) fn enqueue(&self, target: CancelTarget) -> QueuedRequest {
        self.queued.enqueue(target)
    }

    /// Register a queued marker sharing a flag already registered elsewhere,
    /// so a cancel of either registration trips the same request.
    pub(crate) fn enqueue_shared(
        &self,
        target: CancelTarget,
        cancelled: Arc<AtomicBool>,
    ) -> QueuedRequest {
        self.queued.enqueue_with(target, cancelled)
    }

    /// Trip the queued request `target` names, if one is still waiting.
    ///
    /// Returns whether a queued request matched. A request that already holds
    /// the slot is targeted through the in-flight record instead.
    pub(crate) fn cancel_queued(&self, target: CancelTarget) -> bool {
        let flags = self.queued.matched_flags(target);
        if flags.is_empty() {
            return false;
        }
        // Set the flags and wake the slot waiters under the slot state lock,
        // so a waiter cannot check the flag and then sleep past the wakeup.
        // The queued-entries lock is already released, so there is no lock
        // order cycle.
        let _state = lock(&self.slot.state);
        for flag in &flags {
            flag.store(true, Ordering::Release);
        }
        self.slot.available.notify_all();
        true
    }

    pub(crate) fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    /// Register a waiter for `request_id` and return its response channel.
    pub(crate) fn register(&self, request_id: u64) -> Receiver<Result<Response, IpcError>> {
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(request_id, sender);
        receiver
    }

    pub(crate) fn remove_waiter(&self, request_id: u64) {
        lock(&self.pending).remove(&request_id);
    }

    /// Publish the request now occupying the round-trip slot.
    pub(crate) fn publish_in_flight(&self, in_flight: InFlight) {
        lock(&self.in_flight).replace(in_flight);
    }

    /// Clear the in-flight record if it still names `request_id`.
    pub(crate) fn clear_in_flight_if(&self, request_id: u64) {
        clear_in_flight_record(&self.in_flight, request_id);
    }

    /// Clear the in-flight record unconditionally.
    pub(crate) fn clear_in_flight(&self) {
        *lock(&self.in_flight) = None;
    }

    /// Wait for the reader thread to route this request's response under an
    /// absolute deadline computed once at the operation's entry; `None` waits
    /// without a deadline.
    ///
    /// The timeout diagnostic reports the time left when this wait started, not
    /// the leftover at expiry (zero) and not the budget an earlier wait in the
    /// same operation entered with.
    #[cfg(test)]
    pub(crate) fn wait_until(
        &self,
        receiver: &Receiver<Result<Response, IpcError>>,
        deadline: Option<Instant>,
    ) -> Result<Response, IpcError> {
        self.wait_bound(receiver, self.call_deadline(deadline))
    }

    /// The absolute instant and the period an expiry reports for `deadline`.
    ///
    /// An ODBC deadline reports the time left when the operation entered the
    /// wait; an absent deadline (`None`) waits without a deadline and reports
    /// no period.
    pub(crate) fn call_deadline(&self, deadline: Option<Instant>) -> CallDeadline {
        CallDeadline::from_instant(deadline)
    }

    /// Wait for a response under a precomputed [`CallDeadline`].
    pub(crate) fn wait_bound(
        &self,
        receiver: &Receiver<Result<Response, IpcError>>,
        deadline: CallDeadline,
    ) -> Result<Response, IpcError> {
        let Some(at) = deadline.at else {
            return match receiver.recv() {
                Ok(result) => result,
                Err(_) => Err(IpcError::Closed),
            };
        };
        let remaining = at.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(remaining) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(IpcError::Timeout {
                deadline_ms: millis(deadline.report),
            }),
            Err(RecvTimeoutError::Disconnected) => Err(IpcError::Closed),
        }
    }

    /// Install the capabilities the handshake reply advertised.
    pub(crate) fn install_capabilities(&self, capabilities: SidecarCapabilities) {
        *lock(&self.capabilities) = capabilities;
    }

    /// Decide what a cancel call does after reading the in-flight record.
    pub(crate) fn plan_cancel(&self, target: CancelTarget) -> CancelPlan {
        plan_cancel(
            *lock(&self.in_flight),
            target,
            lock(&self.capabilities).supports_cancel,
        )
    }

    /// Take the single cancel-control slot without blocking.
    ///
    /// Returns `None` when another cancel is outstanding; a poisoned lock is
    /// recovered rather than propagated across the FFI boundary.
    pub(crate) fn try_cancel_slot(&self) -> Option<MutexGuard<'_, ()>> {
        try_cancel_slot(&self.cancel_slot)
    }

    /// Route a received response to its waiter and clear its in-flight record.
    ///
    /// The record is cleared as soon as its response is dispatched, so a cancel
    /// cannot target a request the reader already finished.
    pub(crate) fn dispatch(&self, response: Response) {
        self.clear_in_flight_if(response.request_id);
        let mut waiters = lock(&self.pending);
        dispatch_response(&mut waiters, response);
    }

    /// Route a per-request transport failure to the request it names.
    ///
    /// The session stays usable: only that request fails, and a later call
    /// proceeds. The in-flight record and its waiter are cleared only when they
    /// belong to the failing id, so a failure that arrives after its waiter
    /// timed out cannot be delivered to the request now occupying the slot.
    pub(crate) fn dispatch_failure(&self, error: IpcError) {
        let Some(request_id) = error.failed_request_id() else {
            return;
        };
        self.clear_in_flight_if(request_id);
        if let Some(sender) = lock(&self.pending).remove(&request_id) {
            drop(sender.send(Err(error)));
        }
    }

    /// Mark the transport dead and wake every waiter.
    ///
    /// The reader and writer loops call this when they stop, so a waiter fails
    /// promptly instead of running out its deadline.
    pub(crate) fn transport_stopped(&self) {
        self.mark_dead();
        self.wake_waiters();
    }

    pub(crate) fn mark_dead(&self) {
        self.dead.store(true, Ordering::SeqCst);
    }

    /// Remember that the peer rejected the client's credentials.
    pub(crate) fn mark_auth_failure(&self) {
        self.auth_failed.store(true, Ordering::Release);
    }

    pub(crate) fn auth_failed(&self) -> bool {
        self.auth_failed.load(Ordering::Acquire)
    }

    /// Wake every waiter so it observes the closed session.
    pub(crate) fn wake_waiters(&self) {
        lock(&self.pending).clear();
    }

    #[cfg(test)]
    pub(crate) fn pending_is_empty(&self) -> bool {
        lock(&self.pending).is_empty()
    }

    #[cfg(test)]
    pub(crate) fn in_flight_is_none(&self) -> bool {
        lock(&self.in_flight).is_none()
    }

    #[cfg(test)]
    pub(crate) fn queued_is_empty(&self) -> bool {
        lock(&self.queued.entries).is_empty()
    }
}

/// The absolute instant a bounded wait uses and the period an expiry reports.
///
/// One instance is computed at an operation's entry and reused by the slot
/// wait, the response wait, the refresh/retry stages, and the cancel
/// acknowledgement, so a multi-stage operation consumes one bound. `at` is
/// `None` when the operation has no ODBC deadline: the waits then block until
/// the reply, the slot, a cancel, or a transport close, and `report` is zero.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CallDeadline {
    pub(crate) at: Option<Instant>,
    pub(crate) report: Duration,
}

impl CallDeadline {
    /// A deadline `duration` from now, reporting `duration` on expiry.
    pub(crate) fn after(duration: Duration) -> Self {
        Self {
            at: Some(bounded_instant(duration)),
            report: duration,
        }
    }

    /// No deadline: waits until the reply, a cancel, or a transport close.
    pub(crate) fn unbounded() -> Self {
        Self {
            at: None,
            report: Duration::ZERO,
        }
    }

    /// The deadline for an absolute instant computed at an operation's entry.
    ///
    /// The report period is the time left when the wait starts, clamped to at
    /// least 1 ms so an already-expired instant never reports "within 0 ms".
    pub(crate) fn from_instant(at: Option<Instant>) -> Self {
        match at {
            Some(at) => Self {
                at: Some(at),
                report: at
                    .saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(1)),
            },
            None => Self::unbounded(),
        }
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// The furthest instant a bounded wait may name: `now + duration`.
///
/// A configuration value beyond the platform's `Instant` range falls back to
/// [`MAX_BOUND_OFFSET`] instead of panicking, so no registry value can turn an
/// otherwise bounded call into an FFI failure. The fallback is still far beyond
/// any real call, so the call stays bounded.
pub(crate) fn bounded_instant(duration: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(duration)
        .or_else(|| now.checked_add(MAX_BOUND_OFFSET))
        .unwrap_or(now)
}

/// The largest offset [`bounded_instant`] falls back to: one hundred years.
///
/// It is far beyond any ODBC call yet small enough that every supported
/// platform can represent `Instant::now() + offset`.
const MAX_BOUND_OFFSET: Duration = Duration::from_secs(100 * 365 * 24 * 60 * 60);

/// Wait for a response on `receiver` under the per-request deadline.
#[cfg(test)]
fn wait_for(
    receiver: &Receiver<Result<Response, IpcError>>,
    timeout: Option<Duration>,
) -> Result<Response, IpcError> {
    match timeout {
        Some(deadline) => match receiver.recv_timeout(deadline) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(IpcError::Timeout {
                deadline_ms: u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
            }),
            Err(RecvTimeoutError::Disconnected) => Err(IpcError::Closed),
        },
        None => receiver.recv().unwrap_or(Err(IpcError::Closed)),
    }
}

/// Hand a response to the waiter for its request id.
///
/// A response whose id has no waiter is dropped: its request already gave up,
/// and the next request may have registered by then.
fn dispatch_response(waiters: &mut HashMap<u64, Waiter>, response: Response) {
    if let Some(sender) = waiters.remove(&response.request_id) {
        drop(sender.send(Ok(response)));
    }
}

/// Take the single cancel-control slot without blocking.
///
/// Returns `None` when another cancel is outstanding; a poisoned lock is
/// recovered rather than propagated across the FFI boundary.
fn try_cancel_slot(slot: &Mutex<()>) -> Option<MutexGuard<'_, ()>> {
    match slot.try_lock() {
        Ok(guard) => Some(guard),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Clear the in-flight record if it still names `request_id`.
fn clear_in_flight_record(in_flight: &Mutex<Option<InFlight>>, request_id: u64) {
    let mut record = lock(in_flight);
    if record.is_some_and(|in_flight| in_flight.request_id == request_id) {
        *record = None;
    }
}

/// Map a completed cancel exchange onto its outcome.
pub(crate) fn cancel_outcome(
    result: Result<Response, IpcError>,
    request_id: u64,
    target_request_id: u64,
) -> CancelOutcome {
    let response = match result {
        Ok(response) => response,
        // A closed stream or a missed acknowledgement is a transport failure;
        // the caller reports `08001` (ADR 0002 decision 4).
        Err(_) => return CancelOutcome::Transport,
    };
    if response.protocol_version != PROTOCOL_VERSION || response.request_id != request_id {
        return malformed_cancel();
    }
    match response.body {
        Some(response::Body::Cancel(cancel)) if cancel.target_request_id == target_request_id => {
            if cancel.success {
                CancelOutcome::Accepted
            } else {
                CancelOutcome::Rejected {
                    // The transport keeps the server's state verbatim; the
                    // ODBC layer defaults an empty one.
                    sql_state: cancel.sql_state,
                    message: if cancel.error_message.is_empty() {
                        "The sidecar rejected the cancellation".to_owned()
                    } else {
                        cancel.error_message
                    },
                    diagnostics: cancel.diagnostics,
                }
            }
        }
        _ => malformed_cancel(),
    }
}

pub(crate) fn malformed_cancel() -> CancelOutcome {
    CancelOutcome::Rejected {
        // A malformed cancel is a transport-neutral rejection with its own
        // message; the ODBC layer maps the empty state to the general error.
        sql_state: String::new(),
        message: "The sidecar returned an unexpected cancel response".to_owned(),
        diagnostics: Vec::new(),
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_recover()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::CancelResponse;

    fn in_flight(request_id: u64, connection_id: u64, statement_id: Option<u64>) -> InFlight {
        InFlight {
            request_id,
            connection_id: Some(connection_id),
            statement_id,
            deadline: None,
        }
    }

    fn cancel_response(request_id: u64, target_request_id: u64, success: bool) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id,
                accepted: true,
                success,
                sql_state: if success {
                    String::new()
                } else {
                    "HY008".to_owned()
                },
                error_message: String::new(),
                diagnostics: Vec::new(),
            })),
        }
    }

    #[test]
    fn idle_cancel_is_a_success_without_a_frame() {
        for target in [
            CancelTarget::Connection(7),
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        ] {
            assert_eq!(plan_cancel(None, target, false), CancelPlan::NoOperation);
            assert_eq!(plan_cancel(None, target, true), CancelPlan::NoOperation);
        }
    }

    #[test]
    fn a_mismatched_target_is_a_success_without_a_frame() {
        let record = in_flight(1, 7, Some(9));

        assert_eq!(
            plan_cancel(Some(record), CancelTarget::Connection(8), true),
            CancelPlan::NoOperation,
            "a different connection is not cancelled"
        );
        assert_eq!(
            plan_cancel(
                Some(record),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 10,
                },
                true,
            ),
            CancelPlan::NoOperation,
            "a different statement is not cancelled"
        );
    }

    #[test]
    fn unsupported_in_flight_cancel_is_hyc00() {
        let connection = in_flight(1, 7, None);
        assert_eq!(
            plan_cancel(Some(connection), CancelTarget::Connection(7), false),
            CancelPlan::Unsupported
        );

        let statement = in_flight(2, 7, Some(9));
        assert_eq!(
            plan_cancel(
                Some(statement),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 9,
                },
                false,
            ),
            CancelPlan::Unsupported
        );
    }

    #[test]
    fn a_supported_statement_cancel_targets_the_in_flight_request() {
        let record = in_flight(42, 7, Some(9));

        assert_eq!(
            plan_cancel(
                Some(record),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 9,
                },
                true,
            ),
            CancelPlan::Send {
                target_request_id: 42,
                deadline: None,
            }
        );
    }

    #[test]
    fn a_supported_connection_cancel_targets_the_in_flight_request() {
        let record = in_flight(42, 7, None);

        assert_eq!(
            plan_cancel(Some(record), CancelTarget::Connection(7), true),
            CancelPlan::Send {
                target_request_id: 42,
                deadline: None,
            }
        );
    }

    #[test]
    fn only_one_cancel_can_hold_the_control_slot() {
        let slot = Mutex::new(());
        let first = try_cancel_slot(&slot).expect("the first cancel takes the slot");
        assert!(
            try_cancel_slot(&slot).is_none(),
            "a concurrent cancel is advisory and writes no frame"
        );

        drop(first);
        assert!(
            try_cancel_slot(&slot).is_some(),
            "the slot is reusable once the first cancel finishes"
        );
    }

    #[test]
    fn dispatching_a_response_clears_only_its_in_flight_record() {
        let record = Mutex::new(Some(in_flight(42, 7, None)));

        clear_in_flight_record(&record, 41);
        assert!(lock(&record).is_some(), "a different id is not cleared");

        clear_in_flight_record(&record, 42);
        assert!(lock(&record).is_none(), "the matching record is cleared");
    }

    #[test]
    fn a_failure_for_a_stale_request_id_does_not_reach_the_current_request() {
        let session = Session::new();
        let receiver = session.register(7);
        session.publish_in_flight(in_flight(7, 7, None));

        // Request 6 timed out, its waiter is gone, and its slot was reused by
        // request 7. A late failure for request 6 must not be misrouted.
        session.dispatch_failure(IpcError::Server {
            request_id: 6,
            code: "Internal".to_owned(),
            message: "sidecar handler panicked".to_owned(),
        });
        assert!(
            receiver.try_recv().is_err(),
            "the stale failure must not reach the current waiter"
        );
        assert!(
            !session.in_flight_is_none(),
            "the current request keeps its in-flight record"
        );

        session.dispatch(Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(response::Body::Operation(Default::default())),
        });
        let delivered = receiver
            .try_recv()
            .expect("the current waiter receives its response")
            .expect("the reply is a response");
        assert_eq!(delivered.request_id, 7);
        assert!(session.in_flight_is_none());
    }

    #[test]
    fn cancel_responses_route_by_their_request_id() {
        let mut waiters = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        waiters.insert(1, data_sender);
        waiters.insert(2, cancel_sender);

        dispatch_response(&mut waiters, cancel_response(2, 1, true));

        assert!(
            data_receiver.try_recv().is_err(),
            "the data waiter must not receive the cancel acknowledgement"
        );
        let routed = cancel_receiver
            .try_recv()
            .expect("the cancel waiter receives its response")
            .expect("the cancel reply is a response");
        assert_eq!(routed.request_id, 2);
        assert_eq!(cancel_outcome(Ok(routed), 2, 1), CancelOutcome::Accepted);
    }

    #[test]
    fn a_late_response_is_dropped_without_misrouting_it() {
        let mut waiters = HashMap::new();
        let (sender, receiver) = mpsc::channel();
        waiters.insert(5, sender);

        // Request 1 timed out and removed its waiter; the later request 5 is
        // registered when its stale response arrives.
        let late = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(response::Body::Operation(Default::default())),
        };
        dispatch_response(&mut waiters, late);
        assert!(
            receiver.try_recv().is_err(),
            "the late response is dropped, not handed to the later waiter"
        );
        assert_eq!(waiters.len(), 1, "the later waiter stays registered");

        // The later request still receives its own response.
        let own = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 5,
            body: Some(response::Body::Operation(Default::default())),
        };
        dispatch_response(&mut waiters, own);
        assert_eq!(
            receiver
                .try_recv()
                .expect("the registered waiter gets its response")
                .expect("the reply is a response")
                .request_id,
            5
        );
        assert!(waiters.is_empty());
    }

    #[test]
    fn a_cancel_ack_timeout_is_a_transport_failure() {
        let (_sender, receiver) = mpsc::channel::<Result<Response, IpcError>>();
        let error =
            wait_for(&receiver, Some(Duration::from_millis(5))).expect_err("the ack must time out");
        assert!(matches!(error, IpcError::Timeout { .. }));

        let outcome = cancel_outcome(Err(error), 2, 1);
        assert_eq!(outcome, CancelOutcome::Transport);
    }

    #[test]
    fn a_none_deadline_waits_for_the_response() {
        let (sender, receiver) = mpsc::channel::<Result<Response, IpcError>>();
        let responder = std::thread::spawn(move || {
            // Longer than any small test deadline, so a default deadline would
            // have failed this wait.
            std::thread::sleep(Duration::from_millis(100));
            drop(sender.send(Ok(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: 7,
                body: Some(response::Body::Operation(Default::default())),
            })));
        });

        let response = wait_for(&receiver, None).expect("no deadline waits for the reply");
        responder.join().expect("responder");
        assert_eq!(response.request_id, 7);
    }

    #[test]
    fn cancel_outcome_preserves_an_empty_server_sql_state() {
        let response = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 2,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id: 1,
                accepted: true,
                success: false,
                sql_state: String::new(),
                error_message: "rejected".to_owned(),
                diagnostics: Vec::new(),
            })),
        };
        assert_eq!(
            cancel_outcome(Ok(response), 2, 1),
            CancelOutcome::Rejected {
                sql_state: String::new(),
                message: "rejected".to_owned(),
                diagnostics: Vec::new(),
            },
            "the transport keeps the server's state verbatim; the ODBC layer defaults it"
        );
    }

    #[test]
    fn a_failed_cancel_reply_reports_its_sqlstate() {
        assert_eq!(
            cancel_outcome(Ok(cancel_response(2, 1, false)), 2, 1),
            CancelOutcome::Rejected {
                sql_state: "HY008".to_owned(),
                message: "The sidecar rejected the cancellation".to_owned(),
                diagnostics: Vec::new(),
            }
        );

        // A reply for another request id is a protocol failure, not acceptance.
        assert_eq!(
            cancel_outcome(Ok(cancel_response(3, 1, true)), 2, 1),
            malformed_cancel()
        );
    }

    #[test]
    fn acquire_until_expires_while_another_request_holds_the_slot() {
        let session = Session::new();
        let _held = session.request_slot();

        let started = Instant::now();
        let error = session
            .acquire_until(
                Some(Instant::now() + Duration::from_millis(50)),
                Duration::from_millis(50),
                None,
            )
            .expect_err("a held slot must expire the caller's deadline");

        match error {
            IpcError::Timeout { deadline_ms } => assert!(
                (49..=50).contains(&deadline_ms),
                "the timeout reports the wait's budget, not zero: {deadline_ms}"
            ),
            other => panic!("expected a timeout, got {other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the bounded slot wait took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn cancelling_the_head_slot_waiter_releases_the_next_ticket_waiter() {
        let session = Session::new();
        let held = session.request_slot();
        let deadline = || Instant::now() + Duration::from_secs(10);
        let budget = Duration::from_secs(10);
        let head_queued = session.enqueue(CancelTarget::Connection(7));
        let next_queued = session.enqueue(CancelTarget::Connection(8));

        let wait_for_waiters = |count: usize| {
            let started = Instant::now();
            while lock(&session.slot.state).waiters.len() != count {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "slot waiter queue never reached {count} tickets"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };

        std::thread::scope(|scope| {
            let head = scope.spawn(|| {
                let result =
                    session.acquire_until(Some(deadline()), budget, Some(head_queued.flag()));
                result.map(|_guard| ())
            });
            wait_for_waiters(1);

            let next = scope.spawn(|| {
                let result =
                    session.acquire_until(Some(deadline()), budget, Some(next_queued.flag()));
                result.map(|_guard| ())
            });
            wait_for_waiters(2);

            let cancel_started = Instant::now();
            assert!(
                session.cancel_queued(CancelTarget::Connection(7)),
                "the cancel must find the queued head waiter"
            );
            let head_result = head.join().expect("head waiter thread");
            assert!(
                matches!(&head_result, Err(IpcError::Cancelled)),
                "the head waiter reports cancellation, got {head_result:?}"
            );
            assert!(
                cancel_started.elapsed() < Duration::from_secs(2),
                "the cancelled head waiter returned after {:?}",
                cancel_started.elapsed()
            );

            let release_started = Instant::now();
            drop(held);
            let next_result = next.join().expect("next waiter thread");
            assert!(
                next_result.is_ok(),
                "the next ticket waiter takes the freed slot, got {next_result:?}"
            );
            assert!(
                release_started.elapsed() < Duration::from_secs(2),
                "the next ticket waiter acquired after {:?}",
                release_started.elapsed()
            );
        });
    }

    #[test]
    fn try_acquire_returns_none_while_another_request_holds_the_slot() {
        let session = Session::new();
        assert!(
            session.try_acquire().is_some(),
            "a free slot is acquired without waiting"
        );

        let _held = session.request_slot();
        assert!(
            session.try_acquire().is_none(),
            "a held slot is not acquired and the call does not wait"
        );
    }

    #[test]
    fn wait_until_expires_at_the_absolute_instant() {
        let session = Session::new();
        let (_sender, receiver) = mpsc::channel();

        let started = Instant::now();
        let error = session
            .wait_until(&receiver, Some(Instant::now() + Duration::from_millis(50)))
            .expect_err("an unanswered request must expire");

        match error {
            IpcError::Timeout { deadline_ms } => assert!(
                (49..=50).contains(&deadline_ms),
                "the timeout reports the wait's budget, not zero: {deadline_ms}"
            ),
            other => panic!("expected a timeout, got {other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the bounded response wait took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_queued_request_is_tripped_by_its_target_cancel() {
        let session = Session::new();
        let target = CancelTarget::Statement {
            connection_id: 7,
            statement_id: 9,
        };
        let queued = session.enqueue(target);
        assert!(!queued.is_cancelled(), "a fresh marker is not cancelled");

        assert!(
            session.cancel_queued(target),
            "the cancel must find the queued request"
        );
        assert!(
            queued.is_cancelled(),
            "a queued call observes the cancel before it sends"
        );
    }

    #[test]
    fn a_queued_request_for_another_target_is_not_tripped() {
        let session = Session::new();
        let queued = session.enqueue(CancelTarget::Statement {
            connection_id: 7,
            statement_id: 9,
        });

        assert!(
            !session.cancel_queued(CancelTarget::Statement {
                connection_id: 7,
                statement_id: 10,
            }),
            "a cancel for another statement must not match"
        );
        assert!(
            !queued.is_cancelled(),
            "another statement's cancel leaves the queued request waiting"
        );
    }

    #[test]
    fn a_queued_request_for_another_connections_statement_is_not_tripped() {
        let session = Session::new();
        let queued = session.enqueue(CancelTarget::Statement {
            connection_id: 8,
            statement_id: 9,
        });

        assert!(
            !session.cancel_queued(CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            }),
            "a cancel for the same statement id on another connection must not match"
        );
        assert!(
            !queued.is_cancelled(),
            "another connection's statement cancel leaves the queued request waiting"
        );
    }

    #[test]
    fn a_connection_cancel_does_not_trip_another_connections_statement() {
        let session = Session::new();
        let queued = session.enqueue(CancelTarget::Statement {
            connection_id: 7,
            statement_id: 0,
        });

        assert!(
            !session.cancel_queued(CancelTarget::Connection(8)),
            "a cancel for another connection must not match"
        );
        assert!(
            !queued.is_cancelled(),
            "another connection's cancel leaves the queued statement waiting"
        );
    }

    #[test]
    fn a_statement_cancel_does_not_trip_another_request_on_its_connection() {
        let session = Session::new();
        let queued = session.enqueue(CancelTarget::Connection(7));

        assert!(
            !session.cancel_queued(CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            }),
            "a statement cancel must not match a connection target"
        );
        assert!(
            !queued.is_cancelled(),
            "a statement cancel leaves a queued connection request waiting"
        );
    }

    #[test]
    fn a_connection_cancel_trips_a_statement_on_that_connection() {
        let session = Session::new();
        let queued = session.enqueue(CancelTarget::Statement {
            connection_id: 7,
            statement_id: 0,
        });

        assert!(
            session.cancel_queued(CancelTarget::Connection(7)),
            "a connection cancel must find a queued statement on that connection"
        );
        assert!(
            queued.is_cancelled(),
            "the queued statement observes the connection's cancel"
        );
    }

    #[test]
    fn a_none_deadline_waits_without_a_timeout() {
        let session = Session::new();
        let (sender, receiver) = mpsc::channel();
        let reply = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: None,
        };
        let (done_sender, done_receiver) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            sender.send(Ok(reply)).expect("the receiver is waiting");
            done_sender.send(()).expect("the test is waiting");
        });
        let response = session
            .wait_until(&receiver, None)
            .expect("a late reply is delivered without a deadline");
        assert_eq!(response.request_id, 1);
        done_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the sender thread finishes within 5 s");
        handle.join().expect("sender thread");
    }

    #[test]
    fn call_deadline_keeps_an_explicit_instant_and_leaves_none_unbounded() {
        let session = Session::new();
        let explicit = Instant::now() + Duration::from_secs(5);
        let bounded = session.call_deadline(Some(explicit));
        assert_eq!(bounded.at, Some(explicit));
        assert!(bounded.report <= Duration::from_secs(5));
        let unbounded = session.call_deadline(None);
        assert_eq!(unbounded.at, None);
        assert_eq!(unbounded.report, Duration::ZERO);
        let past = Instant::now() - Duration::from_secs(1);
        let expired = session.call_deadline(Some(past));
        assert_eq!(expired.at, Some(past));
        assert_eq!(expired.report, Duration::from_millis(1));
    }
}
