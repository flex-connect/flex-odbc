//! Transport-agnostic request/response dispatch.
//!
//! A [`Session`] is the protocol half of a sidecar connection: it holds the
//! pending waiters, the one-data and one-cancel round-trip slots, the in-flight
//! record cancel reads, request-id routing, the `supports_cancel` capability,
//! and the per-request deadline. Session supervision (spawn or connect,
//! threads, abort) lives in [`crate::supervisor::SessionSupervisor`], which
//! shares a `Session` with its reader and writer threads.
//!
//! ## Dispatch
//!
//! One data request is outstanding per environment at a time and the sidecar
//! answers in order. Responses are routed by `request_id`. An ordered session
//! (the pipe) also lets a lone waiter of the response's kind accept a
//! mismatched id so its echo check reports a protocol error instead of a
//! deadline, never crossing data and cancel kinds. An unordered session (gRPC)
//! drops a response whose id has no waiter: its request already gave up, and
//! calls may complete out of order.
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
//! missed deadline follows the transport's fate: the pipe kills the session,
//! so later calls fail fast (ADR 0002 decision 2), while gRPC cancels only the
//! request and keeps the session usable (ADR 0007 §3).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use flex_odbc_proto::{Response, request, response};

use crate::error::IpcError;
use crate::ipc::PROTOCOL_VERSION;

/// Which channel a pending response belongs to.
///
/// The lone-waiter fallback must not hand a cancel acknowledgement to a data
/// waiter (or vice versa), so waiters are tagged and the fallback only considers
/// waiters of the same kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaiterKind {
    Data,
    Cancel,
}

type Waiter = (WaiterKind, Sender<Response>);

/// Responses awaiting their waiter, keyed by the request id they answer.
type Pending = Mutex<HashMap<u64, Waiter>>;

/// The data request occupying the round-trip slot, readable by cancel without
/// taking that slot (ADR 0002 decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InFlight {
    pub(crate) request_id: u64,
    pub(crate) connection_id: Option<u64>,
    pub(crate) statement_id: Option<u64>,
    /// The deadline this request waits under. A cancel acknowledgement of this
    /// request waits under the same deadline.
    pub(crate) deadline: Option<Duration>,
}

impl InFlight {
    /// Record the target a request addresses, if any.
    pub(crate) fn from_body(
        request_id: u64,
        body: &request::Body,
        deadline: Option<Duration>,
    ) -> Self {
        let (connection_id, statement_id) = match body {
            request::Body::Connect(request) => (Some(request.connection_id), None),
            request::Body::Disconnect(request) => (Some(request.connection_id), None),
            request::Body::FreeConnect(request) => (Some(request.connection_id), None),
            request::Body::GetInfo(request) => (Some(request.connection_id), None),
            request::Body::AuthConfig(request) => (Some(request.connection_id), None),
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
    /// The sidecar answered but did not report success.
    Rejected { sql_state: String, message: String },
    /// The pipe closed or the acknowledgement missed its deadline.
    Transport,
}

impl CancelOutcome {
    /// The SQLSTATE a failed cancel reports; `None` means success.
    pub fn sql_state(&self) -> Option<&str> {
        match self {
            Self::NoOperation | Self::Accepted => None,
            Self::Unsupported => Some("HYC00"),
            Self::Rejected { sql_state, .. } => Some(if sql_state.is_empty() {
                "HY000"
            } else {
                sql_state
            }),
            Self::Transport => Some("08001"),
        }
    }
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
        deadline: Option<Duration>,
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
        // The statement form is an advisory no-op until sidecar workers can
        // interrupt a running operation (ADR 0002 decision 4, interim rule).
        CancelTarget::Statement { .. } => CancelPlan::NoOperation,
        CancelTarget::Connection(_) => CancelPlan::Send {
            target_request_id: record.request_id,
            deadline: record.deadline,
        },
    }
}

/// The protocol state of one sidecar connection.
pub(crate) struct Session {
    pending: Pending,
    /// Set when the transport stops; the pipe's deadline fate also sets it
    /// early, while gRPC's per-request abort leaves it clear.
    dead: AtomicBool,
    /// One data request in flight per environment (ADR 0002 decision 1).
    slot: Mutex<()>,
    /// The request currently occupying `slot`, readable by cancel without the
    /// slot (ADR 0002 decision 3). The reader clears it as soon as the response
    /// arrives.
    in_flight: Mutex<Option<InFlight>>,
    /// At most one cancel control request outstanding (ADR 0002 decision 4).
    cancel_slot: Mutex<()>,
    /// Whether the sidecar advertised `HelloResponse.supports_cancel`.
    supports_cancel: AtomicBool,
    /// Set when a peer rejected the client's credentials. The fatal transport
    /// error is reported to the in-flight waiter as `Unauthenticated` instead
    /// of the generic closed-session error.
    auth_failed: AtomicBool,
    /// Whether responses arrive in request order. The pipe answers in order and
    /// keeps the lone-waiter fallback; gRPC calls may complete out of order
    /// after a timeout, so it drops a response with no waiter.
    ordered: bool,
}

impl Session {
    /// An ordered session: the pipe, and every test that models in-order
    /// delivery.
    pub(crate) fn new() -> Self {
        Self::with_order(true)
    }

    /// An unordered session for a transport whose calls may complete out of
    /// order, so a late response is dropped rather than misrouted.
    #[cfg(feature = "grpc")]
    pub(crate) fn new_remote() -> Self {
        Self::with_order(false)
    }

    fn with_order(ordered: bool) -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            dead: AtomicBool::new(false),
            slot: Mutex::new(()),
            in_flight: Mutex::new(None),
            cancel_slot: Mutex::new(()),
            supports_cancel: AtomicBool::new(false),
            auth_failed: AtomicBool::new(false),
            ordered,
        }
    }

    /// Hold the data round-trip slot for the duration of a request.
    pub(crate) fn request_slot(&self) -> MutexGuard<'_, ()> {
        lock(&self.slot)
    }

    pub(crate) fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    /// Register a waiter for `request_id` and return its response channel.
    pub(crate) fn register(&self, request_id: u64, kind: WaiterKind) -> Receiver<Response> {
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(request_id, (kind, sender));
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

    /// Wait for the reader thread to route this request's response under the
    /// request's deadline; `None` waits without a deadline.
    pub(crate) fn wait(
        &self,
        receiver: &Receiver<Response>,
        deadline: Option<Duration>,
    ) -> Result<Response, IpcError> {
        wait_for(receiver, deadline)
    }

    /// Record the capability the handshake reply advertised.
    pub(crate) fn set_supports_cancel(&self, supported: bool) {
        self.supports_cancel.store(supported, Ordering::Release);
    }

    /// Decide what a cancel call does after reading the in-flight record.
    pub(crate) fn plan_cancel(&self, target: CancelTarget) -> CancelPlan {
        plan_cancel(
            *lock(&self.in_flight),
            target,
            self.supports_cancel.load(Ordering::Acquire),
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
        dispatch_response(&mut waiters, response, self.ordered);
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
}

/// Wait for a response on `receiver` under the per-request deadline.
fn wait_for(
    receiver: &Receiver<Response>,
    timeout: Option<Duration>,
) -> Result<Response, IpcError> {
    match timeout {
        Some(deadline) => match receiver.recv_timeout(deadline) {
            Ok(response) => Ok(response),
            Err(RecvTimeoutError::Timeout) => Err(IpcError::Timeout {
                deadline_ms: u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
            }),
            Err(RecvTimeoutError::Disconnected) => Err(IpcError::Closed),
        },
        None => receiver.recv().map_err(|_| IpcError::Closed),
    }
}

/// Hand a response to the waiter for its request id.
///
/// With a single waiter of the response's kind, an ordered session routes a
/// mismatched id to it so the waiter's echo check reports a protocol error
/// instead of a deadline. The fallback is limited to the same kind so a late
/// cancel acknowledgement cannot reach a data waiter (or the reverse); it also
/// requires exactly one waiter of that kind.
///
/// An unordered session (gRPC) drops a response whose id has no waiter: its
/// request already gave up, and the next request may have registered by then.
fn dispatch_response(waiters: &mut HashMap<u64, Waiter>, response: Response, ordered: bool) {
    if let Some((_, sender)) = waiters.remove(&response.request_id) {
        let _ = sender.send(response);
        return;
    }

    if !ordered {
        return;
    }

    let kind = match &response.body {
        Some(response::Body::Cancel(_)) => WaiterKind::Cancel,
        _ => WaiterKind::Data,
    };
    let sole = {
        let mut matching = waiters
            .iter()
            .filter(|(_, (waiter_kind, _))| *waiter_kind == kind);
        match (matching.next(), matching.next()) {
            (Some((id, _)), None) => Some(*id),
            _ => None,
        }
    };
    if let Some(id) = sole {
        if let Some((_, sender)) = waiters.remove(&id) {
            let _ = sender.send(response);
        }
    }
    // Otherwise the request already gave up; drop the late response.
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
        // A closed pipe or a missed acknowledgement is a transport failure;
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
                    sql_state: if cancel.sql_state.is_empty() {
                        "HY000".to_owned()
                    } else {
                        cancel.sql_state
                    },
                    message: if cancel.error_message.is_empty() {
                        "The sidecar rejected the cancellation".to_owned()
                    } else {
                        cancel.error_message
                    },
                }
            }
        }
        _ => malformed_cancel(),
    }
}

pub(crate) fn malformed_cancel() -> CancelOutcome {
    CancelOutcome::Rejected {
        sql_state: "HY000".to_owned(),
        message: "The sidecar returned an unexpected cancel response".to_owned(),
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
        assert_eq!(CancelOutcome::NoOperation.sql_state(), None);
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
        assert_eq!(CancelOutcome::Unsupported.sql_state(), Some("HYC00"));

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
    fn a_statement_cancel_is_an_advisory_success_when_supported() {
        let record = in_flight(1, 7, Some(9));

        assert_eq!(
            plan_cancel(
                Some(record),
                CancelTarget::Statement {
                    connection_id: 7,
                    statement_id: 9,
                },
                true,
            ),
            CancelPlan::NoOperation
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
    fn cancel_responses_route_by_their_request_id() {
        let mut waiters = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        waiters.insert(1, (WaiterKind::Data, data_sender));
        waiters.insert(2, (WaiterKind::Cancel, cancel_sender));

        dispatch_response(&mut waiters, cancel_response(2, 1, true), true);

        assert!(
            data_receiver.try_recv().is_err(),
            "the data waiter must not receive the cancel acknowledgement"
        );
        let routed = cancel_receiver
            .try_recv()
            .expect("the cancel waiter receives its response");
        assert_eq!(routed.request_id, 2);
        assert_eq!(cancel_outcome(Ok(routed), 2, 1), CancelOutcome::Accepted);
    }

    #[test]
    fn the_lone_waiter_fallback_does_not_cross_data_and_cancel() {
        // A mismatched data response must not reach a lone cancel waiter.
        let mut only_cancel = HashMap::new();
        let (cancel_sender, cancel_receiver) = mpsc::channel();
        only_cancel.insert(2, (WaiterKind::Cancel, cancel_sender));
        let data_response = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 3,
            body: Some(response::Body::Operation(Default::default())),
        };
        dispatch_response(&mut only_cancel, data_response, true);
        assert!(cancel_receiver.try_recv().is_err());
        assert_eq!(only_cancel.len(), 1, "the cancel waiter stays registered");

        // A mismatched cancel response must not reach a lone data waiter.
        let mut only_data = HashMap::new();
        let (data_sender, data_receiver) = mpsc::channel();
        only_data.insert(1, (WaiterKind::Data, data_sender));
        dispatch_response(&mut only_data, cancel_response(2, 1, true), true);
        assert!(data_receiver.try_recv().is_err());
        assert_eq!(only_data.len(), 1, "the data waiter stays registered");
    }

    #[test]
    fn an_unordered_session_drops_a_late_response_without_misrouting_it() {
        let mut waiters = HashMap::new();
        let (sender, receiver) = mpsc::channel();
        waiters.insert(5, (WaiterKind::Data, sender));

        // Request 1 timed out and removed its waiter; the later request 5 is
        // registered when its stale response arrives.
        let late = Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(response::Body::Operation(Default::default())),
        };
        dispatch_response(&mut waiters, late, false);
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
        dispatch_response(&mut waiters, own, false);
        assert_eq!(
            receiver
                .try_recv()
                .expect("the registered waiter gets its response")
                .request_id,
            5
        );
        assert!(waiters.is_empty());
    }

    #[test]
    fn a_cancel_ack_timeout_is_a_transport_failure() {
        let (_sender, receiver) = mpsc::channel::<Response>();
        let error =
            wait_for(&receiver, Some(Duration::from_millis(5))).expect_err("the ack must time out");
        assert!(matches!(error, IpcError::Timeout { .. }));

        let outcome = cancel_outcome(Err(error), 2, 1);
        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(outcome.sql_state(), Some("08001"));
    }

    #[test]
    fn a_none_deadline_waits_for_the_response() {
        let (sender, receiver) = mpsc::channel::<Response>();
        let responder = std::thread::spawn(move || {
            // Longer than any small test deadline, so a default deadline would
            // have failed this wait.
            std::thread::sleep(Duration::from_millis(100));
            let _ = sender.send(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: 7,
                body: Some(response::Body::Operation(Default::default())),
            });
        });

        let response = wait_for(&receiver, None).expect("no deadline waits for the reply");
        responder.join().expect("responder");
        assert_eq!(response.request_id, 7);
    }

    #[test]
    fn a_failed_cancel_reply_reports_its_sqlstate() {
        assert_eq!(
            cancel_outcome(Ok(cancel_response(2, 1, false)), 2, 1),
            CancelOutcome::Rejected {
                sql_state: "HY008".to_owned(),
                message: "The sidecar rejected the cancellation".to_owned(),
            }
        );

        // A reply for another request id is a protocol failure, not acceptance.
        assert_eq!(
            cancel_outcome(Ok(cancel_response(3, 1, true)), 2, 1),
            malformed_cancel()
        );
    }
}
