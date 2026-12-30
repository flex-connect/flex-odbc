//! Sidecar session lifecycle and request/response.
//!
//! A [`Sidecar`] composes two halves. A [`Session`] holds the protocol dispatch
//! state, and a [`TransportRuntime`] owns the transport's split halves, reader
//! and writer threads, and the per-request abort action. The runtime shares the
//! session with both threads.
//!
//! The environment clones this handle so the registry lock is never held across
//! a round trip (ADR 0002 decision 3).
//!
//! The ODBC domain talks to the sidecar through the object-safe
//! [`SidecarClient`] trait (implemented by [`Sidecar`]) and establishes a
//! client from a connection plan through [`SidecarConnector`]
//! ([`GrpcSidecarConnector`] in production), so domain tests can inject a fake
//! client without a transport (ADR 0024).

use std::collections::{BTreeSet, VecDeque};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use flex_odbc_proto::{
    AllocEnvRequest, CancelRequest, GetInfoValue, HelloRequest, HelloResponse, OperationResponse,
    Request, request, response, zeroize_body,
};
use prost::Message as _;

use crate::error::{
    IpcError, LaunchError, ProtocolError, ReestablishError, SidecarError, TransportError,
};
use crate::ipc::PROTOCOL_VERSION;
use crate::ipc::{SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport};
use crate::session::{
    self, CallDeadline, InFlight, QueuedRequest, Session, SlotGuard, bounded_instant, lock,
};

pub(crate) use crate::session::{CancelOutcome, CancelTarget};

/// The hello capability bits that gate structured authentication.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AuthCapabilities {
    pub supports_auth_material: bool,
    pub supports_auth_config: bool,
    pub supports_integrated_auth: bool,
    pub supports_certificate_auth: bool,
}

impl AuthCapabilities {
    /// The full structured path: `auth_config`, then `auth`.
    pub fn sends_auth_config(self) -> bool {
        self.supports_auth_material && self.supports_auth_config
    }

    /// `ConnectRequest.auth` is gated by the material bit alone.
    pub fn sends_connect_auth(self) -> bool {
        self.supports_auth_material
    }

    /// `IntegratedAuth` needs both the material bit and the integrated bit; a
    /// bit set without the material bit is ignored (ADR 0011 decision 4).
    pub fn sends_integrated_auth(self) -> bool {
        self.supports_auth_material && self.supports_integrated_auth
    }

    /// `CertificateAuth` needs both the material bit and the certificate bit; a
    /// bit set without the material bit is ignored (ADR 0011 decision 4).
    pub fn sends_certificate_auth(self) -> bool {
        self.supports_auth_material && self.supports_certificate_auth
    }
}

/// The ODBC functions a sidecar advertised as unimplemented, as a bitmap of
/// `SQL_API_*` ids built through [`crate::odbc::functions::id`], plus the
/// original names for diagnostics.
///
/// The bitmap is immutable after handshake and shared behind an `Arc`, so
/// cloning a [`SidecarCapabilities`] snapshot copies neither the set nor the
/// strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FunctionBitmap {
    inner: Option<Arc<FunctionBitmapData>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct FunctionBitmapData {
    ids: BTreeSet<u16>,
    names: Vec<String>,
}

impl FunctionBitmap {
    /// Build the bitmap from the names a `HelloResponse` advertised.
    pub fn from_names(names: &[String]) -> Self {
        if names.is_empty() {
            return Self::default();
        }
        let mut data = FunctionBitmapData::default();
        for name in names {
            let symbol = if name.starts_with("SQL_API_") {
                name.clone()
            } else {
                format!("SQL_API_{}", name.to_ascii_uppercase())
            };
            if let Some(id) = crate::odbc::functions::id(&symbol) {
                data.ids.insert(id);
            }
            data.names.push(name.clone());
        }
        Self {
            inner: Some(Arc::new(data)),
        }
    }

    /// Whether `function_id` is in the bitmap.
    pub fn contains(&self, function_id: u16) -> bool {
        self.inner
            .as_ref()
            .is_some_and(|data| data.ids.contains(&function_id))
    }

    /// The advertised names, in the order the sidecar sent them.
    pub fn names(&self) -> &[String] {
        self.inner
            .as_ref()
            .map_or(&[], |data| data.names.as_slice())
    }
}

/// The capability bits a `HelloResponse` advertised, built once at handshake.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SidecarCapabilities {
    pub supports_cancel: bool,
    pub supports_auth_material: bool,
    pub supports_auth_config: bool,
    pub supports_integrated_auth: bool,
    pub supports_certificate_auth: bool,
    pub supports_auth_refresh: bool,
    pub supports_static_cursor: bool,
    pub supports_bookmarks: bool,
    pub supports_output_parameters: bool,
    pub supports_set_pos: bool,
    pub supports_enumeration: bool,
    pub supports_wide_decimal: bool,
    pub supports_raw_sql: bool,
    pub supports_type_info: bool,
    pub supports_txn_capable: bool,
    pub supports_get_info_advertisement: bool,
    pub supports_parameter_arrays: bool,
    pub supports_transactions: bool,
    pub supports_user_name: bool,
    pub supports_bulk_operations: bool,
    pub supports_browse_connect: bool,
    pub unimplemented: FunctionBitmap,
}

impl SidecarCapabilities {
    /// The structured-authentication bits.
    pub fn auth(&self) -> AuthCapabilities {
        AuthCapabilities {
            supports_auth_material: self.supports_auth_material,
            supports_auth_config: self.supports_auth_config,
            supports_integrated_auth: self.supports_integrated_auth,
            supports_certificate_auth: self.supports_certificate_auth,
        }
    }

    /// Whether bookmarks are usable: they ride on the static snapshot, so both
    /// capability bits are required (ADR 0010 decision 12).
    pub fn bookmarks(&self) -> bool {
        self.supports_static_cursor && self.supports_bookmarks
    }

    /// Effective bulk read capability (ADR 0040): a static snapshot plus the
    /// bulk-operations bit.
    pub fn bulk_read(&self) -> bool {
        self.supports_static_cursor && self.supports_bulk_operations
    }

    /// Effective bulk write capability (ADR 0040): bulk read plus positioned
    /// updates.
    pub fn bulk_write(&self) -> bool {
        self.bulk_read() && self.supports_set_pos
    }

    /// Whether `SQLBulkOperations` by-bookmark reads are usable.
    pub fn bulk_by_bookmark_read(&self) -> bool {
        self.bulk_read() && self.bookmarks()
    }

    /// Whether `SQLBulkOperations` by-bookmark writes are usable.
    pub fn bulk_by_bookmark_write(&self) -> bool {
        self.bulk_write() && self.bookmarks()
    }

    /// The ODBC functions the sidecar advertised as unimplemented.
    pub fn unimplemented_names(&self) -> Vec<String> {
        self.unimplemented.names().to_vec()
    }
}

impl From<&HelloResponse> for SidecarCapabilities {
    fn from(hello: &HelloResponse) -> Self {
        Self {
            supports_cancel: hello.supports_cancel,
            supports_auth_material: hello.supports_auth_material,
            supports_auth_config: hello.supports_auth_config,
            supports_integrated_auth: hello.supports_integrated_auth,
            supports_certificate_auth: hello.supports_certificate_auth,
            supports_auth_refresh: hello.supports_auth_refresh,
            supports_static_cursor: hello.supports_static_cursor,
            supports_bookmarks: hello.supports_bookmarks,
            supports_output_parameters: hello.supports_output_parameters,
            supports_set_pos: hello.supports_set_pos,
            supports_enumeration: hello.supports_enumeration,
            supports_wide_decimal: hello.supports_wide_decimal,
            supports_raw_sql: hello.supports_raw_sql,
            supports_type_info: hello.supports_type_info,
            supports_txn_capable: hello.supports_txn_capable,
            supports_get_info_advertisement: hello.supports_get_info_advertisement,
            supports_parameter_arrays: hello.supports_parameter_arrays,
            supports_transactions: hello.supports_transactions,
            supports_user_name: hello.supports_user_name,
            supports_bulk_operations: hello.supports_bulk_operations,
            supports_browse_connect: hello.supports_browse_connect,
            unimplemented: FunctionBitmap::from_names(&hello.unimplemented_functions),
        }
    }
}

#[allow(unreachable_pub)]
pub struct Sidecar {
    /// Pending waiters, round-trip slots, and in-flight record, shared with the
    /// reader and writer threads.
    session: Arc<Session>,
    /// The transport halves and their threads.
    transport: TransportRuntime,
    /// Capability bits from the handshake (ADR 0009, 0010, 0011, 0015, 0019).
    capabilities: OnceLock<SidecarCapabilities>,
    /// The raw `HelloResponse.get_info_values` list from the handshake, before
    /// the environment validates and installs it (ADR 0028).
    get_info_values: Mutex<Vec<GetInfoValue>>,
    /// Teardown notices deferred while another request held the round-trip
    /// slot. They are written when the slot is next free, in order.
    deferred: Mutex<VecDeque<DeferredNotice>>,
    /// The number of request bodies the conditional-clone helper has cloned.
    #[cfg(test)]
    refresh_clones: std::sync::atomic::AtomicUsize,
}

/// Reports the disposition of a deferred teardown notice when the slot freed.
///
/// The flush can run on another thread, so the reporter is `Send + Sync +
/// 'static`. It receives the frame name and `Some(error)` when the write
/// failed, or `None` when the write succeeded, so the owner can clear a
/// pending orphan that a successful deferred resend resolved.
pub(crate) type TeardownFailureReporter =
    Box<dyn Fn(&str, Option<&IpcError>) + Send + Sync + 'static>;

/// The most teardown notices that may queue behind one busy round-trip slot.
/// A notice queued when the deque is full drops the oldest and reports it.
const MAX_DEFERRED_NOTICES: usize = 64;

/// One teardown notice queued while another request held the round-trip slot.
struct DeferredNotice {
    request: Request,
    frame: &'static str,
    report: TeardownFailureReporter,
}

/// Holds the round-trip slot and flushes deferred teardown notices when the
/// holder releases it.
///
/// The owned slot guard drops after this type's `Drop` returns, so the flush
/// runs while the slot is still held and no other frame can take it.
struct SlotFlushGuard<'a> {
    sidecar: &'a Sidecar,
    _slot: SlotGuard<'a>,
}

impl Drop for SlotFlushGuard<'_> {
    fn drop(&mut self) {
        self.sidecar.flush_deferred();
    }
}

/// The disposition of a notification-only teardown frame.
#[derive(Debug)]
pub enum NotifyOutcome {
    /// The frame was written and its reply observed under the teardown
    /// deadline.
    Sent,
    /// The round-trip slot was busy; the frame was queued and is written when
    /// the slot is next free.
    Deferred,
    /// The frame could not be written. The server-side cursor or connection is
    /// leaked until the session ends, so the caller records the failure.
    Failed(IpcError),
}

impl PartialEq for NotifyOutcome {
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Sent, Self::Sent)
                | (Self::Deferred, Self::Deferred)
                | (Self::Failed(_), Self::Failed(_))
        )
    }
}

#[allow(unreachable_pub)]
impl Sidecar {
    /// Connect to the gRPC sidecar the plan names for an environment.
    pub fn connect_grpc(plan: &crate::transport::GrpcClientPlan) -> Result<Self, SidecarError> {
        // The session bounds every wait that has no ODBC deadline by the
        // configured transport backstop.
        let session = Arc::new(Session::with_backstop(plan.max_call));
        let transport = TransportRuntime::connect(plan, &session)?;
        Ok(Self::from_parts(session, transport))
    }

    /// A plaintext channel for the transport tests. Production constructors
    /// never accept plaintext.
    #[cfg(test)]
    pub(crate) fn connect_grpc_plaintext(endpoint: &str) -> Result<Self, SidecarError> {
        let session = Arc::new(Session::new());
        let transport = TransportRuntime::connect_plaintext(endpoint, &session)?;
        Ok(Self::from_parts(session, transport))
    }

    fn from_parts(session: Arc<Session>, transport: TransportRuntime) -> Self {
        Self {
            session,
            transport,
            capabilities: OnceLock::new(),
            get_info_values: Mutex::new(Vec::new()),
            deferred: Mutex::new(VecDeque::new()),
            #[cfg(test)]
            refresh_clones: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Whether the session was marked dead, for the transport tests.
    #[cfg(test)]
    pub(crate) fn session_is_dead(&self) -> bool {
        self.session.is_dead()
    }

    /// How many request bodies the conditional-clone helper has cloned.
    #[cfg(test)]
    pub(crate) fn refresh_clone_count(&self) -> usize {
        self.refresh_clones.load(Ordering::Relaxed)
    }

    /// Install the capabilities the handshake reply advertised.
    pub fn install_capabilities(&self, capabilities: SidecarCapabilities) {
        self.capabilities.get_or_init(|| capabilities.clone());
        self.session.install_capabilities(capabilities);
    }

    /// The capabilities the handshake reply advertised.
    pub fn capabilities(&self) -> SidecarCapabilities {
        self.capabilities.get().cloned().unwrap_or_default()
    }

    /// Record the raw `get_info_values` list the handshake reply carried.
    pub fn install_get_info_values(&self, values: Vec<GetInfoValue>) {
        *lock(&self.get_info_values) = values;
    }

    /// The raw `get_info_values` list from the handshake reply.
    pub fn get_info_values(&self) -> Vec<GetInfoValue> {
        lock(&self.get_info_values).clone()
    }

    /// A transport-less sidecar for unit tests in sibling modules.
    #[cfg(test)]
    pub(crate) fn test_stub() -> (Self, Receiver<Request>) {
        struct NoopAbort;

        impl SessionAbort for NoopAbort {
            fn abort(&self) {}
        }

        let (writer, requests) = mpsc::channel::<Request>();
        let sidecar = Self {
            session: Arc::new(Session::new()),
            transport: TransportRuntime::from_parts(Box::new(NoopAbort), writer),
            capabilities: OnceLock::new(),
            get_info_values: Mutex::new(Vec::new()),
            deferred: Mutex::new(VecDeque::new()),
            refresh_clones: std::sync::atomic::AtomicUsize::new(0),
        };
        (sidecar, requests)
    }

    /// Deliver a scripted response to a waiting request in unit tests.
    #[cfg(test)]
    pub(crate) fn dispatch_for_test(&self, response: flex_odbc_proto::Response) {
        self.session.dispatch(response);
    }

    /// Deliver a scripted per-request failure to a waiting request in unit
    /// tests.
    #[cfg(test)]
    pub(crate) fn dispatch_failure_for_test(&self, error: IpcError) {
        self.session.dispatch_failure(error);
    }

    /// The auth capability bits the handshake reply advertised.
    pub fn auth_capabilities(&self) -> AuthCapabilities {
        self.capabilities
            .get()
            .map(SidecarCapabilities::auth)
            .unwrap_or_default()
    }

    /// Send one versioned request and decode the enveloped response.
    ///
    /// `deadline` is the ODBC attribute's deadline for this operation; `None`
    /// is bounded by the transport backstop. It is converted to one absolute
    /// instant at this entry so the slot wait, the response wait, and any
    /// refresh stage consume the same bound.
    pub fn request(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.session.call_deadline(deadline.map(bounded_instant));
        self.request_until(request_id, body, deadline)
    }

    /// Send one request under the absolute deadline computed once at the
    /// operation's entry.
    pub(crate) fn request_until(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
    ) -> Result<response::Body, IpcError> {
        self.request_until_queued(request_id, body, deadline, None)
    }

    /// Send one request under `deadline` with a queued marker registered
    /// before the channel reopened, shared with the session's own marker.
    pub(crate) fn request_until_queued(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        queued: Option<QueuedRequest>,
    ) -> Result<response::Body, IpcError> {
        let in_flight = InFlight::from_body(request_id, &body, Some(deadline.at));
        self.request_as(request_id, body, deadline, in_flight, queued)
    }

    /// Send one request with the in-flight record cancellation reads.
    ///
    /// A mid-session refresh publishes its frames without a statement id, so a
    /// statement-level cancel stays advisory while a connection cancel still
    /// targets them (ADR 0009 decision 6).
    fn request_as(
        &self,
        request_id: u64,
        mut body: request::Body,
        deadline: CallDeadline,
        mut in_flight: InFlight,
        pre_queued: Option<QueuedRequest>,
    ) -> Result<response::Body, IpcError> {
        // Register the queued marker before the slot wait, so a cancel that
        // targets this request trips it and the frame is never written. A
        // marker registered before a channel reopen shares its flag with the
        // session's marker, so either registration trips the same request.
        let queued = in_flight.target().map(|target| match &pre_queued {
            Some(pre) => self.session.enqueue_shared(target, pre.shared_flag()),
            None => self.session.enqueue(target),
        });

        // Hold the round-trip slot, never the environment's sidecar lock. The
        // operation computed one absolute instant at entry, so this wait and
        // the response wait share it and a call queued behind another request's
        // round trip cannot outlive the operation's own timeout. An absent ODBC
        // deadline was bounded by the transport backstop at entry.
        let bound = deadline;
        // The in-flight record carries the same instant, so a cancel of a
        // request with no ODBC deadline still waits under the backstop.
        in_flight.deadline = Some(bound.at);
        // A cancel can trip either the session's marker or the shared marker
        // registered before a channel reopen; both name the same flag when
        // both exist, so the slot wait observes the cancel promptly.
        let cancelled = queued
            .as_ref()
            .or(pre_queued.as_ref())
            .map(QueuedRequest::flag);
        let slot = match self
            .session
            .acquire_until(bound.at, bound.report, cancelled)
        {
            Ok(slot) => slot,
            Err(error) => {
                zeroize_body(&mut body);
                // A cancel that tripped the queued marker before the wait
                // expired reports cancellation, not a timeout.
                if queued_cancelled(&queued, &pre_queued) {
                    return Err(IpcError::Cancelled);
                }
                return Err(error);
            }
        };
        let _slot = SlotFlushGuard {
            sidecar: self,
            _slot: slot,
        };
        // The slot is ours; a cancel that tripped the marker before the frame
        // is written still cancels it. The marker stays registered until the
        // in-flight record is published under the writer lock.
        if queued_cancelled(&queued, &pre_queued) {
            // A cancel tripped this request before its frame was written. The
            // transport reports a neutral cancellation; the ODBC layer maps it
            // to the cancel state.
            zeroize_body(&mut body);
            return Err(IpcError::Cancelled);
        }

        // A deferred teardown notice goes out before this request, so it keeps
        // its place in the frame order.
        self.flush_deferred();

        if self.session.is_dead() {
            zeroize_body(&mut body);
            return Err(IpcError::Closed);
        }

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        // A host-built request over the transport bound is refused here, before
        // it reaches the writer: it is a per-request failure, not a dead
        // channel. The parameter budget is reserved against this same bound so
        // the check normally fires only for a request the caller assembled.
        let encoded_len = check_request_size(&request)?;
        let receiver = self.session.register(request_id);

        // Re-check after registering so a reader that exited concurrently
        // wakes this waiter instead of leaving it to run out its deadline.
        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return Err(IpcError::Closed);
        }

        // Publish the in-flight record and enqueue the request under the same
        // short lock. Enqueueing is non-blocking, so the caller is never stuck
        // in a write; a concurrent cancel goes through the same channel, so
        // its request cannot be written before the request it targets. The
        // queued marker is checked and dropped inside the publish closure while
        // the writer lock is held: a cancel that took the same lock either
        // tripped it first or sees the published in-flight record.
        let sent = self
            .transport
            .write_after(request, encoded_len, Some(bound.at), move || {
                let cancelled = queued_cancelled(&queued, &pre_queued);
                drop(queued);
                drop(pre_queued);
                if cancelled {
                    return Err(IpcError::Cancelled);
                }
                self.session.publish_in_flight(in_flight);
                Ok(())
            });
        if let Err(error) = sent {
            self.session.remove_waiter(request_id);
            self.session.clear_in_flight_if(request_id);
            return Err(if matches!(error, IpcError::Cancelled) {
                IpcError::Cancelled
            } else {
                IpcError::Closed
            });
        }

        let response = match self.session.wait_bound(&receiver, bound) {
            Ok(response) => response,
            Err(error) => {
                self.session.remove_waiter(request_id);
                self.session.clear_in_flight_if(request_id);
                if matches!(error, IpcError::Timeout { .. }) {
                    // A missed deadline abandons only this request; the
                    // transport cancels the in-flight RPC and keeps the session.
                    self.transport.abort_request();
                }
                // A fatal authentication rejection wakes the waiter through
                // the closed-session path; report the specific cause so the
                // entrypoints can post `08S01` rather than a generic failure.
                if self.session.auth_failed() && matches!(error, IpcError::Closed) {
                    return Err(IpcError::Unauthenticated);
                }
                return Err(error);
            }
        };
        self.session.clear_in_flight_if(request_id);

        if response.protocol_version != PROTOCOL_VERSION {
            return Err(IpcError::Protocol(ProtocolError::new(format!(
                "sidecar replied with protocol version {} (expected {PROTOCOL_VERSION})",
                response.protocol_version
            ))));
        }
        if response.request_id != request_id {
            return Err(IpcError::Protocol(ProtocolError::new(format!(
                "sidecar echoed request id {} (expected {request_id})",
                response.request_id
            ))));
        }
        response
            .body
            .ok_or_else(|| IpcError::Protocol(ProtocolError::new("response carried no body")))
    }

    /// Send one internal refresh or retry frame.
    ///
    /// A mid-session refresh publishes its frames without a statement id, so a
    /// statement-level cancel stays advisory while a connection cancel still
    /// targets them (ADR 0009 decision 6).
    pub(crate) fn request_internal(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        connection_id: u64,
    ) -> Result<response::Body, IpcError> {
        self.request_as(
            request_id,
            body,
            deadline,
            internal_in_flight(request_id, connection_id, Some(deadline.at)),
            None,
        )
    }

    /// Send one notification-only teardown frame without blocking behind an
    /// in-flight query.
    ///
    /// The frame uses a non-blocking slot acquisition. When another request
    /// holds the round-trip slot the frame is queued and the caller returns
    /// immediately; the queued frame is written when the slot is next free.
    /// `frame` names the notice and `report` observes the deferred write's
    /// outcome on the environment that queued it (`Some(error)` on failure,
    /// `None` on success).
    pub(crate) fn notify(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
        frame: &'static str,
        report: TeardownFailureReporter,
    ) -> NotifyOutcome {
        let Some(slot) = self.session.try_acquire() else {
            let notice = DeferredNotice {
                request: Request {
                    protocol_version: PROTOCOL_VERSION,
                    request_id,
                    body: Some(body),
                },
                frame,
                report,
            };
            let dropped = {
                let mut deferred = lock(&self.deferred);
                let dropped = if deferred.len() >= MAX_DEFERRED_NOTICES {
                    deferred.pop_front()
                } else {
                    None
                };
                deferred.push_back(notice);
                dropped
            };
            if let Some(dropped) = dropped {
                let DeferredNotice {
                    frame: dropped_frame,
                    report: dropped_report,
                    ..
                } = dropped;
                let error = IpcError::Protocol(ProtocolError::new(format!(
                    "the deferred teardown queue is full (cap {MAX_DEFERRED_NOTICES}); the notice was dropped"
                )));
                dropped_report(dropped_frame, Some(&error));
            }
            return NotifyOutcome::Deferred;
        };
        let _slot = SlotFlushGuard {
            sidecar: self,
            _slot: slot,
        };
        // A deferred notice goes out first, in order, before this one.
        self.flush_deferred();
        self.send_notice(request_id, body, deadline)
    }

    /// Write every deferred teardown notice, in order.
    ///
    /// Called while the caller holds the round-trip slot, so the notices keep
    /// their place ahead of the caller's own frame. A failed write drops the
    /// notice and invokes its reporter with the error, which records the
    /// failure on the environment that queued it; a successful write invokes
    /// its reporter with `None`, so an owner can clear its pending orphan.
    fn flush_deferred(&self) {
        loop {
            let Some(notice) = lock(&self.deferred).pop_front() else {
                return;
            };
            let DeferredNotice {
                request,
                frame,
                report,
            } = notice;
            let encoded_len = request.encoded_len();
            if let Err(error) = self.transport.write(request, encoded_len, None) {
                crate::trace::warn(format_args!(
                    "flex-odbc: the {frame} teardown notice failed: {error}"
                ));
                report(frame, Some(&error));
                return;
            }
            report(frame, None);
        }
    }

    /// Write one teardown frame and observe its reply under `deadline`.
    fn send_notice(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
    ) -> NotifyOutcome {
        if self.session.is_dead() {
            return NotifyOutcome::Failed(IpcError::Closed);
        }
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        };
        let receiver = self.session.register(request_id);
        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return NotifyOutcome::Failed(IpcError::Closed);
        }
        // The operation computed one absolute instant at entry; a notice with
        // no ODBC deadline is bounded by the transport backstop.
        let bound = self.session.call_deadline(deadline);
        let encoded_len = request.encoded_len();
        if self
            .transport
            .write(request, encoded_len, Some(bound.at))
            .is_err()
        {
            self.session.remove_waiter(request_id);
            return NotifyOutcome::Failed(IpcError::Closed);
        }
        let response = match self.session.wait_bound(&receiver, bound) {
            Ok(response) => response,
            Err(error) => {
                self.session.remove_waiter(request_id);
                return NotifyOutcome::Failed(error);
            }
        };
        if response.protocol_version != PROTOCOL_VERSION || response.request_id != request_id {
            return NotifyOutcome::Failed(IpcError::Protocol(ProtocolError::new(format!(
                "sidecar replied to a teardown notice with an unexpected envelope (request {})",
                response.request_id
            ))));
        }
        match response.body {
            Some(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
                NotifyOutcome::Sent
            }
            Some(response::Body::Operation(operation)) => NotifyOutcome::Failed(IpcError::Server {
                request_id,
                // The ODBC layer owns the SQLSTATE; the transport keeps the
                // server's state verbatim, even when it is empty.
                code: operation.sql_state,
                message: operation.error_message,
            }),
            _ => NotifyOutcome::Failed(IpcError::Protocol(ProtocolError::new(
                "the sidecar returned an unexpected response to a teardown notice",
            ))),
        }
    }

    /// Cancel the in-flight request `target` names, without taking the
    /// round-trip slot (ADR 0002 decision 4).
    ///
    /// The request goes out only when the sidecar advertised support and the
    /// target matches the in-flight record. A request still queued for the slot
    /// is tripped in place, so it returns `HY008` without writing its frame.
    pub fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        // The writer lock serializes the queued trip and the in-flight read
        // with the publish closure in `write_after`, so a cancel that arrives
        // as the request publishes either trips the marker first or observes
        // the in-flight record. The frame send runs after the lock is released.
        let plan = {
            let _writer = lock(&self.transport.writer);
            let _queued = self.session.cancel_queued(target);
            self.session.plan_cancel(target)
        };
        match plan {
            session::CancelPlan::NoOperation => CancelOutcome::NoOperation,
            session::CancelPlan::Unsupported => CancelOutcome::Unsupported,
            session::CancelPlan::Send {
                target_request_id,
                deadline,
            } => {
                // At most one cancel control request may be outstanding. A
                // concurrent cancel is advisory: report success without a
                // frame rather than blocking or queueing (ADR 0002).
                let Some(_cancel_slot) = self.session.try_cancel_slot() else {
                    return CancelOutcome::NoOperation;
                };
                self.send_cancel(request_id, target_request_id, deadline)
            }
        }
    }

    /// Write one `CancelRequest` and wait for its acknowledgement under the
    /// deadline of the operation it targets.
    ///
    /// `deadline` is the target operation's absolute instant, or `None` when
    /// the operation has no ODBC deadline; the transport backstop then bounds
    /// the acknowledgement. The remaining duration is computed here, when the
    /// cancel runs, so a cancel issued late in the target's life cannot outlive
    /// it.
    fn send_cancel(
        &self,
        request_id: u64,
        target_request_id: u64,
        deadline: Option<Instant>,
    ) -> CancelOutcome {
        if self.session.is_dead() {
            return CancelOutcome::Transport;
        }

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(request::Body::Cancel(CancelRequest { target_request_id })),
        };
        let receiver = self.session.register(request_id);

        if self.session.is_dead() {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }
        let bound = self.session.call_deadline(deadline);
        let encoded_len = request.encoded_len();
        if self
            .transport
            .write(request, encoded_len, Some(bound.at))
            .is_err()
        {
            self.session.remove_waiter(request_id);
            return CancelOutcome::Transport;
        }

        let result = self.session.wait_bound(&receiver, bound);
        if result.is_err() {
            self.session.remove_waiter(request_id);
            if matches!(result, Err(IpcError::Timeout { .. } | IpcError::Closed)) {
                // A missed acknowledgement abandons only this control request.
                self.transport.abort_request();
            }
        }
        session::cancel_outcome(result, request_id, target_request_id)
    }

    /// Terminate the transport, stop the reader and writer threads, and close
    /// the session. The caller sends `free_env` first.
    ///
    /// Idempotent and error-swallowing, so it is safe from `Drop` and from any
    /// thread that holds a cloned handle.
    pub fn shutdown(&self) {
        self.terminate();
    }

    /// Run the per-request abort action, for the reader-loop fate test.
    #[cfg(test)]
    fn abort_request(&self) {
        self.transport.abort_request();
    }

    fn terminate(&self) {
        self.transport.terminate(&self.session);
    }
}

/// The sidecar session surface the ODBC domain uses. Object-safe; stored as
/// `Arc<dyn SidecarClient>`.
pub(crate) trait SidecarClient: Send + Sync + 'static {
    fn request(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError>;
    fn request_until(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
    ) -> Result<response::Body, IpcError>;
    /// Send one request with a queued marker registered before a channel
    /// reopen; the marker stays registered until the request publishes.
    fn request_until_queued(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        queued: Option<QueuedRequest>,
    ) -> Result<response::Body, IpcError> {
        if queued.as_ref().is_some_and(|queued| queued.is_cancelled()) {
            drop(queued);
            return Err(IpcError::Cancelled);
        }
        drop(queued);
        self.request_until(request_id, body, deadline)
    }
    fn request_internal(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        connection_id: u64,
    ) -> Result<response::Body, IpcError>;
    fn notify(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
        frame: &'static str,
        report: TeardownFailureReporter,
    ) -> NotifyOutcome;
    fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome;
    fn shutdown(&self);
    fn capabilities(&self) -> SidecarCapabilities;
    fn install_capabilities(&self, capabilities: SidecarCapabilities);
    fn get_info_values(&self) -> Vec<GetInfoValue>;
    fn install_get_info_values(&self, values: Vec<GetInfoValue>);
    fn auth_capabilities(&self) -> AuthCapabilities;
    #[cfg(test)]
    fn session_is_dead(&self) -> bool;

    /// Deliver a scripted response to a waiting request in unit tests.
    #[cfg(test)]
    fn dispatch_for_test(&self, _response: flex_odbc_proto::Response) {}

    /// Deliver a scripted per-request failure to a waiting request in unit
    /// tests.
    #[cfg(test)]
    fn dispatch_failure_for_test(&self, _error: IpcError) {}
}

impl SidecarClient for Sidecar {
    fn request(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        Self::request(self, request_id, body, deadline)
    }

    fn request_until(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
    ) -> Result<response::Body, IpcError> {
        Self::request_until(self, request_id, body, deadline)
    }

    fn request_until_queued(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        queued: Option<QueuedRequest>,
    ) -> Result<response::Body, IpcError> {
        Self::request_until_queued(self, request_id, body, deadline, queued)
    }

    fn request_internal(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        connection_id: u64,
    ) -> Result<response::Body, IpcError> {
        Self::request_internal(self, request_id, body, deadline, connection_id)
    }

    fn notify(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
        frame: &'static str,
        report: TeardownFailureReporter,
    ) -> NotifyOutcome {
        Self::notify(self, request_id, body, deadline, frame, report)
    }

    fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome {
        Self::cancel(self, request_id, target)
    }

    fn shutdown(&self) {
        Self::shutdown(self);
    }

    fn capabilities(&self) -> SidecarCapabilities {
        Self::capabilities(self)
    }

    fn install_capabilities(&self, capabilities: SidecarCapabilities) {
        Self::install_capabilities(self, capabilities);
    }

    fn get_info_values(&self) -> Vec<GetInfoValue> {
        Self::get_info_values(self)
    }

    fn install_get_info_values(&self, values: Vec<GetInfoValue>) {
        Self::install_get_info_values(self, values);
    }

    fn auth_capabilities(&self) -> AuthCapabilities {
        Self::auth_capabilities(self)
    }

    #[cfg(test)]
    fn session_is_dead(&self) -> bool {
        Self::session_is_dead(self)
    }

    #[cfg(test)]
    fn dispatch_for_test(&self, response: flex_odbc_proto::Response) {
        Self::dispatch_for_test(self, response);
    }

    #[cfg(test)]
    fn dispatch_failure_for_test(&self, error: IpcError) {
        Self::dispatch_failure_for_test(self, error);
    }
}

/// Establishes a sidecar client from a resolved connection plan.
pub(crate) trait SidecarConnector: Send + Sync + 'static {
    fn connect(
        &self,
        plan: &crate::transport::GrpcClientPlan,
    ) -> Result<Arc<dyn SidecarClient>, SidecarError>;
}

/// The production connector: acquires (or launches) the gRPC sidecar.
pub(crate) struct GrpcSidecarConnector;

impl SidecarConnector for GrpcSidecarConnector {
    fn connect(
        &self,
        plan: &crate::transport::GrpcClientPlan,
    ) -> Result<Arc<dyn SidecarClient>, SidecarError> {
        let sidecar = crate::launcher::acquire(plan)?;
        Ok(sidecar as Arc<dyn SidecarClient>)
    }
}

/// Test-only entries to the refresh/retry policy.
///
/// The loop and its SQLSTATE mapping live in [`crate::odbc::auth::RetryPolicy`];
/// these wrappers drive it against an in-process writer so the clone behavior
/// is observable without a transport.
#[cfg(test)]
#[allow(unreachable_pub)]
impl Sidecar {
    /// The duration-based test entry to the refresh path.
    pub(crate) fn request_with_refresh(
        &self,
        next_request_id: &AtomicU64,
        connection_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
        refresh: Option<&crate::odbc::auth::RefreshContext>,
    ) -> Result<response::Body, IpcError> {
        let deadline = deadline.map(|duration| Instant::now() + duration);
        self.request_with_refresh_until(next_request_id, connection_id, body, deadline, refresh)
    }

    /// The absolute-deadline test entry to the refresh path.
    pub(crate) fn request_with_refresh_until(
        &self,
        next_request_id: &AtomicU64,
        connection_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
        refresh: Option<&crate::odbc::auth::RefreshContext>,
    ) -> Result<response::Body, IpcError> {
        let deadline = self.session.call_deadline(deadline);
        let send = |body: request::Body, internal: bool| {
            let request_id = next_request_id.fetch_add(1, Ordering::Relaxed);
            if internal {
                self.request_internal(request_id, body, deadline, connection_id)
            } else {
                self.request_until(request_id, body, deadline)
            }
        };
        let (result, cloned) = crate::odbc::auth::RetryPolicy::run(
            connection_id,
            refresh,
            self.capabilities
                .get()
                .is_some_and(|caps| caps.supports_auth_refresh),
            body,
            send,
            || self.shutdown(),
        );
        if cloned {
            self.refresh_clones.fetch_add(1, Ordering::Relaxed);
        }
        result
    }
}

/// The fixed host deadline for the environment's `hello` and `alloc_env`
/// handshake, and for environment-level lifecycle requests that have no DBC
/// attribute yet. No ODBC timeout attribute applies before a DBC exists
/// (ADR 0007 decision 7).
pub(crate) const ENV_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(test)]
thread_local! {
    pub(crate) static ENV_HANDSHAKE_TIMEOUT_OVERRIDE: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

/// The handshake deadline. A unit test can shorten it so the 30 s constant is
/// not slept through.
pub(crate) fn env_handshake_deadline() -> Duration {
    #[cfg(test)]
    if let Some(deadline) = ENV_HANDSHAKE_TIMEOUT_OVERRIDE.with(std::cell::Cell::get) {
        return deadline;
    }
    ENV_HANDSHAKE_TIMEOUT
}

/// Why establishing a session failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EstablishFailure {
    /// The channel, handshake, or first call failed at the transport level.
    #[error("{0}")]
    Transport(#[source] TransportError),
    /// The handshake deadline expired. It follows the establish-time rule
    /// rather than failing the allocation.
    #[error("{0}")]
    Timeout(String),
    /// The peer reported a per-request server failure. The response is a
    /// `HY000` failure of the establishing call, not a dead channel.
    #[error("{0}")]
    Server(String),
    /// The sidecar answered `alloc_env` but rejected it.
    #[error("{0}")]
    Rejected(String),
    /// The sidecar process could not be launched.
    #[error("{0}")]
    Launch(#[source] LaunchError),
}

impl EstablishFailure {
    pub(crate) fn from_ipc(context: &str, error: IpcError) -> Self {
        let message = format!("{context}: {error}");
        if matches!(&error, IpcError::Timeout { .. }) {
            Self::Timeout(message)
        } else if error.is_server_failure() {
            Self::Server(message)
        } else {
            Self::Transport(TransportError::with_source(message, error))
        }
    }

    /// A transparent reopen failure is reported by the calling operation under
    /// its normal classification, and the idle environment stays able to retry.
    pub(crate) fn into_ipc(self) -> IpcError {
        IpcError::Reestablish(ReestablishError::new(self.to_string()))
    }
}

/// Send `hello` and `alloc_env` on an established channel, record the
/// advertised capabilities, and return the next unused request id.
///
/// `first_request_id` and the id after it are consumed by the two handshake
/// frames, so a reopen keeps request numbering monotonic.
pub(crate) fn run_handshake(
    sidecar: &dyn SidecarClient,
    first_request_id: u64,
    deadline: Duration,
) -> Result<u64, EstablishFailure> {
    let deadline = Some(deadline);
    let hello = sidecar.request(
        first_request_id,
        request::Body::Hello(HelloRequest {
            min_version: PROTOCOL_VERSION,
            max_version: PROTOCOL_VERSION,
            supports_cancel: true,
            supports_auth_material: true,
            supports_auth_config: true,
            supports_static_cursor: true,
            supports_auth_refresh: true,
            supports_output_parameters: true,
            supports_integrated_auth: true,
            supports_bookmarks: true,
            supports_set_pos: true,
            supports_enumeration: true,
            supports_type_info: true,
            supports_certificate_auth: true,
            supports_get_info_advertisement: true,
            supports_parameter_arrays: true,
            supports_transactions: true,
            supports_bulk_operations: true,
            supports_browse_connect: true,
        }),
        deadline,
    );
    match hello {
        Ok(response::Body::Hello(hello)) if hello.version == PROTOCOL_VERSION => {
            sidecar.install_capabilities(SidecarCapabilities::from(&hello));
            sidecar.install_get_info_values(hello.get_info_values);
        }
        Ok(response::Body::Hello(hello)) => {
            return Err(EstablishFailure::Transport(TransportError::new(format!(
                "sidecar selected unsupported protocol version {}",
                hello.version
            ))));
        }
        Ok(_) => {
            return Err(EstablishFailure::Transport(TransportError::new(
                "sidecar returned an unexpected handshake response",
            )));
        }
        Err(error) => {
            return Err(EstablishFailure::from_ipc(
                "sidecar handshake failed",
                error,
            ));
        }
    }

    let opened = sidecar.request(
        first_request_id + 1,
        request::Body::AllocEnv(AllocEnvRequest {}),
        deadline,
    );
    match opened {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            Ok(first_request_id + 2)
        }
        Ok(response::Body::Operation(operation)) => Err(EstablishFailure::Rejected(
            if operation.error_message.is_empty() {
                "the sidecar rejected alloc_env".to_owned()
            } else {
                operation.error_message
            },
        )),
        Ok(_) => Err(EstablishFailure::Transport(TransportError::new(
            "sidecar returned an unexpected alloc_env response",
        ))),
        Err(error) => Err(EstablishFailure::from_ipc("alloc_env failed", error)),
    }
}

fn operation_succeeded(operation: &OperationResponse) -> bool {
    matches!(
        flex_odbc_proto::OperationStatus::try_from(operation.status),
        Ok(flex_odbc_proto::OperationStatus::Success
            | flex_odbc_proto::OperationStatus::SuccessWithInfo)
    ) || (operation.status == 0 && operation.success)
}

/// The in-flight record for an internal refresh or retry frame: a connection
/// cancel still targets it, but a statement cancel stays advisory.
fn internal_in_flight(request_id: u64, connection_id: u64, deadline: Option<Instant>) -> InFlight {
    InFlight {
        request_id,
        connection_id: Some(connection_id),
        statement_id: None,
        deadline,
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// The transport half of a sidecar connection: the split send and receive
/// halves, the abort action, and the reader and writer threads.
///
/// One reader thread owns the receive half and dispatches each response to its
/// waiter by `request_id`; a writer thread owns the send half and writes queued
/// requests in order, so a caller never blocks in a message write without a
/// deadline.
struct TransportRuntime {
    /// The transport's abort and close action.
    abort: Box<dyn SessionAbort>,
    /// Requests queued for the writer thread. Only this thread touches the
    /// transport, so messages stay atomic and FIFO.
    writer: Mutex<Option<Writer>>,
    reader: Mutex<Option<JoinHandle<()>>>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
}

/// The writer channel of a transport.
///
/// The live channel carries the request's measured encoded length and absolute
/// deadline so the gRPC call checks the size and sends the deadline as
/// `grpc-timeout`; the in-process test channel records the request alone and
/// ignores the length.
enum Writer {
    Live(Sender<(Request, usize, Option<Instant>)>),
    #[cfg(test)]
    Test(Sender<Request>),
}

impl Writer {
    fn send(
        &self,
        request: Request,
        encoded_len: usize,
        deadline: Option<Instant>,
    ) -> Result<(), IpcError> {
        match self {
            Self::Live(sender) => sender
                .send((request, encoded_len, deadline))
                .map_err(|_| IpcError::Closed),
            #[cfg(test)]
            Self::Test(sender) => sender.send(request).map_err(|_| IpcError::Closed),
        }
    }
}

impl TransportRuntime {
    /// Connect to the gRPC sidecar the plan names and supervise its channel
    /// session.
    fn connect(
        plan: &crate::transport::GrpcClientPlan,
        session: &Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect(plan)?;
        Self::start(Box::new(transport), session)
    }

    /// A plaintext channel for the transport tests.
    #[cfg(test)]
    fn connect_plaintext(endpoint: &str, session: &Arc<Session>) -> Result<Self, SidecarError> {
        let transport = crate::ipc::grpc::GrpcTransport::connect_plaintext(endpoint)
            .map_err(SidecarError::Connect)?;
        Self::start(Box::new(transport), session)
    }

    /// Split the transport seam and start the writer and reader threads.
    fn start(
        transport: Box<dyn SessionTransport>,
        session: &Arc<Session>,
    ) -> Result<Self, SidecarError> {
        let SessionParts {
            sender: session_sender,
            receiver: session_receiver,
            abort,
        } = transport.into_split();

        // The writer thread is the only writer, so messages stay atomic and
        // FIFO. Enqueueing is non-blocking even when the peer has stopped
        // reading.
        let (request_sender, request_receiver) =
            mpsc::channel::<(Request, usize, Option<Instant>)>();
        let writer_session = Arc::clone(session);
        let writer_thread = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-writer".to_owned())
            .spawn(move || write_loop(session_sender, &request_receiver, &writer_session))
        {
            Ok(handle) => handle,
            Err(error) => {
                abort.close();
                return Err(SidecarError::Thread(error));
            }
        };

        let reader_session = Arc::clone(session);
        let reader_handle = match std::thread::Builder::new()
            .name("flex-odbc-sidecar-reader".to_owned())
            .spawn(move || read_loop(session_receiver, &reader_session))
        {
            Ok(handle) => handle,
            Err(error) => {
                // The transport is already open; dropping the sender ends the
                // writer thread and closing unblocks it.
                drop(request_sender);
                abort.close();
                drop(writer_thread.join());
                return Err(SidecarError::Thread(error));
            }
        };

        Ok(Self {
            abort,
            writer: Mutex::new(Some(Writer::Live(request_sender))),
            reader: Mutex::new(Some(reader_handle)),
            writer_thread: Mutex::new(Some(writer_thread)),
        })
    }

    /// Enqueue one request for the writer thread under `deadline`.
    ///
    /// The short writer mutex serializes enqueueing with the request path, so
    /// a cancel request cannot overtake the data request it targets. Enqueueing
    /// is non-blocking and the writer thread keeps messages whole.
    fn write(
        &self,
        request: Request,
        encoded_len: usize,
        deadline: Option<Instant>,
    ) -> Result<(), IpcError> {
        self.write_after(request, encoded_len, deadline, || Ok(()))
    }

    /// Enqueue one request, running `publish` under the same short writer lock.
    ///
    /// This keeps the in-flight record visible before the writer can take the
    /// request, so a concurrent cancel cannot be written before the request it
    /// targets. `publish` runs only when a writer is still attached. The
    /// deadline travels with the request so the gRPC call carries it.
    fn write_after(
        &self,
        request: Request,
        encoded_len: usize,
        deadline: Option<Instant>,
        publish: impl FnOnce() -> Result<(), IpcError>,
    ) -> Result<(), IpcError> {
        let sender = lock(&self.writer);
        let sender = sender.as_ref().ok_or(IpcError::Closed)?;
        publish()?;
        sender.send(request, encoded_len, deadline)
    }

    /// Stop queueing requests by dropping the writer channel's sender.
    fn close_writer(&self) {
        let _ = lock(&self.writer).take();
    }

    /// The per-request action for a missed request or cancel acknowledgement:
    /// cancel the in-flight RPC, leaving the session usable.
    fn abort_request(&self) {
        self.abort.abort();
    }

    /// Terminate the transport and join the threads.
    ///
    /// Closing cancels in-flight calls and wakes the reader with `Closed` so it
    /// exits. Idempotent.
    fn terminate(&self, session: &Session) {
        session.mark_dead();
        // Stop queueing first. The sender sits behind a short mutex and the
        // channel is unbounded, so this cannot wait behind a writer that is
        // blocked.
        self.close_writer();
        self.abort.close();
        session.wake_waiters();
        session.clear_in_flight();
        self.join();
    }

    /// Join the writer thread, then the reader thread.
    ///
    /// The caller closes the transport first so both threads are unblocked.
    fn join(&self) {
        if let Some(handle) = lock(&self.writer_thread).take() {
            drop(handle.join());
        }
        if let Some(handle) = lock(&self.reader).take() {
            drop(handle.join());
        }
    }

    /// A runtime with finished thread handles and a live writer channel, so
    /// policy can be tested without a transport.
    #[cfg(test)]
    fn from_parts(abort: Box<dyn SessionAbort>, writer: Sender<Request>) -> Self {
        Self {
            abort,
            writer: Mutex::new(Some(Writer::Test(writer))),
            reader: Mutex::new(Some(std::thread::spawn(|| {}))),
            writer_thread: Mutex::new(Some(std::thread::spawn(|| {}))),
        }
    }
}

/// Whether either queued marker registration was tripped by a cancel.
fn queued_cancelled(queued: &Option<QueuedRequest>, pre_queued: &Option<QueuedRequest>) -> bool {
    queued.as_ref().is_some_and(|queued| queued.is_cancelled())
        || pre_queued
            .as_ref()
            .is_some_and(|queued| queued.is_cancelled())
}

/// Refuse a request the transport cannot carry before it reaches the writer.
///
/// Returns the measured encoded length so the caller passes it down the send
/// path instead of measuring the request again. The failure is per-request:
/// the session stays usable, and the calling handle reports
/// `SQL_ERROR`/`HY000`.
fn check_request_size(request: &Request) -> Result<usize, IpcError> {
    let encoded_len = request.encoded_len();
    if encoded_len > crate::ipc::grpc::MAX_MESSAGE_SIZE {
        Err(IpcError::OversizeRequest {
            encoded_len,
            limit: crate::ipc::grpc::MAX_MESSAGE_SIZE,
        })
    } else {
        Ok(encoded_len)
    }
}

/// Write queued requests to the session, in order.
///
/// This is the only writer, so messages stay whole and FIFO. A write error
/// means the connection is gone: mark the transport dead and wake every waiter,
/// exactly as the reader loop does. The loop also ends when `close_writer`
/// drops the sender.
fn write_loop(
    mut sender: Box<dyn SessionSender>,
    receiver: &Receiver<(Request, usize, Option<Instant>)>,
    session: &Arc<Session>,
) {
    while let Ok((request, encoded_len, deadline)) = receiver.recv() {
        if sender.send(request, encoded_len, deadline).is_err() {
            break;
        }
    }

    session.transport_stopped();
}

/// Receive responses and hand each to the waiter registered for its id.
///
/// The in-flight record is cleared as soon as its response is dispatched, so a
/// cancel cannot target a request the reader already finished.
///
/// `IpcError::Aborted` and `IpcError::Timeout` are per-request events: the
/// request's own waiter has already stopped waiting or expires on its own
/// deadline, so the reader discards them and keeps receiving, which is how a
/// timeout leaves the session usable. A server-reported per-request failure is
/// routed by its request id and also keeps the session usable. Every other
/// receive error or a clean EOF stops the loop and marks the transport dead,
/// so waiters fail promptly; a decode failure surfaces as `IpcError::Decode`
/// from `recv`.
fn read_loop(mut receiver: Box<dyn SessionReceiver>, session: &Arc<Session>) {
    loop {
        match receiver.recv() {
            Ok(response) => session.dispatch(response),
            Err(IpcError::Aborted | IpcError::Timeout { .. }) => continue,
            Err(error) if error.is_server_failure() => session.dispatch_failure(error),
            Err(error) => {
                if error.is_auth_failure() {
                    session.mark_auth_failure();
                }
                break;
            }
        }
    }

    session.transport_stopped();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use flex_odbc_proto::{
        AllocEnvRequest, ConnectRequest, DescribeParamResponse, GetInfoValue, HelloRequest,
        HelloResponse, Response, get_info_value,
    };

    use crate::oauth::config::OAuth2Config;
    use crate::oauth::http::{self, ScriptedTransport, TokenMode};
    use crate::odbc::auth::{RefreshContext, Seams};
    use crate::odbc::handles;
    use crate::secret::Secret;
    use crate::setup_engine::dsn::ConnectionString;
    use crate::transport::GrpcClientPlan;

    /// Records how often the seam's abort action ran.
    struct RecordingAbort(Arc<AtomicUsize>);

    impl SessionAbort for RecordingAbort {
        fn abort(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A `Sidecar` with finished thread handles, a live writer channel, and a
    /// recording abort, so policy can be tested without a transport.
    fn test_sidecar(aborts: Arc<AtomicUsize>) -> (Sidecar, Receiver<Request>) {
        let (writer, requests) = mpsc::channel::<Request>();
        let sidecar = Sidecar {
            session: Arc::new(Session::new()),
            transport: TransportRuntime::from_parts(Box::new(RecordingAbort(aborts)), writer),
            capabilities: OnceLock::new(),
            get_info_values: Mutex::new(Vec::new()),
            deferred: Mutex::new(VecDeque::new()),
            refresh_clones: std::sync::atomic::AtomicUsize::new(0),
        };
        (sidecar, requests)
    }

    fn test_plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        }
    }

    /// Install `sidecar` into a registry environment and allocate one
    /// connection under it.
    fn environment_with_test_sidecar(
        sidecar: Sidecar,
    ) -> (
        Arc<handles::Environment>,
        Arc<handles::Connection>,
        Arc<Sidecar>,
    ) {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        let sidecar = Arc::new(sidecar);
        env.install_sidecar(sidecar.clone(), test_plan(), 0);
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(7)).expect("connection");
        let dbc = handles::get_dbc(dbc_id).expect("connection object");
        (env, dbc, sidecar)
    }

    fn install_capabilities(sidecar: &Sidecar, update: impl FnOnce(&mut SidecarCapabilities)) {
        let mut capabilities = sidecar.capabilities();
        update(&mut capabilities);
        sidecar.install_capabilities(capabilities);
    }

    fn ok_operation(request_id: u64) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success: true,
                    ..Default::default()
                },
            )),
        }
    }

    /// Run the handshake against a scripted reply, returning the sidecar and the
    /// `supports_enumeration` bit the host actually put on its hello.
    fn handshake_with(advertised: bool) -> (Sidecar, bool) {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        let session = Arc::clone(&sidecar.session);
        let host_advertised = std::thread::scope(|scope| {
            let responder = scope.spawn(move || {
                let hello = requests.recv().expect("hello reaches the writer");
                let host_advertised = match &hello.body {
                    Some(request::Body::Hello(request)) => request.supports_enumeration,
                    _ => panic!("the first frame is hello"),
                };
                session.dispatch(Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id: hello.request_id,
                    body: Some(response::Body::Hello(HelloResponse {
                        version: PROTOCOL_VERSION,
                        supports_enumeration: advertised,
                        ..Default::default()
                    })),
                });
                let alloc = requests.recv().expect("alloc_env reaches the writer");
                session.dispatch(ok_operation(alloc.request_id));
                host_advertised
            });
            run_handshake(&sidecar, 0, Duration::from_millis(100)).expect("handshake");
            responder.join().expect("responder")
        });
        (sidecar, host_advertised)
    }

    #[test]
    fn handshake_advertises_enumeration_and_records_an_omitted_bit() {
        let (sidecar, host_advertised) = handshake_with(false);

        assert!(
            host_advertised,
            "the host advertises enumeration on every hello"
        );
        assert!(
            !sidecar.capabilities().supports_enumeration,
            "a sidecar that omits the bit is recorded as unsupported"
        );
    }

    #[test]
    fn establish_failure_launch_renders_the_launch_error_diagnostic() {
        let expected = "the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value";
        let error = EstablishFailure::Launch(LaunchError::NotReady {
            attempts: 3,
            exit_code: Some(2),
            tail: "--launch-material-stdin requires a value".into(),
        });
        assert_eq!(error.to_string(), expected);
        let wrapped = SidecarError::Launch(LaunchError::NotReady {
            attempts: 3,
            exit_code: Some(2),
            tail: "--launch-material-stdin requires a value".into(),
        });
        let text = wrapped.to_string();
        assert!(
            text.starts_with("could not start the sidecar process: "),
            "{text}"
        );
        assert!(text.ends_with(expected), "{text}");
    }

    #[test]
    fn sidecar_capabilities_copies_supports_raw_sql() {
        let hello = HelloResponse {
            supports_raw_sql: true,
            ..Default::default()
        };
        assert!(SidecarCapabilities::from(&hello).supports_raw_sql);
        assert!(!SidecarCapabilities::from(&HelloResponse::default()).supports_raw_sql);
    }

    #[test]
    fn sidecar_capabilities_copies_supports_get_info_advertisement() {
        let hello = HelloResponse {
            supports_get_info_advertisement: true,
            ..Default::default()
        };
        assert!(SidecarCapabilities::from(&hello).supports_get_info_advertisement);
        assert!(
            !SidecarCapabilities::from(&HelloResponse::default()).supports_get_info_advertisement
        );
    }

    #[test]
    fn sidecar_capabilities_copies_supports_txn_capable() {
        let hello = HelloResponse {
            supports_txn_capable: true,
            ..Default::default()
        };
        assert!(SidecarCapabilities::from(&hello).supports_txn_capable);
        assert!(!SidecarCapabilities::from(&HelloResponse::default()).supports_txn_capable);
    }

    #[test]
    fn sidecar_capabilities_copies_supports_transactions_independently() {
        // Bit 19 is the SQL_TXN_CAPABLE reporting and transaction gate
        // (ADR 0036); bit 23 is retained for wire compatibility only.
        let execution_only = HelloResponse {
            supports_transactions: true,
            ..Default::default()
        };
        let capabilities = SidecarCapabilities::from(&execution_only);
        assert!(capabilities.supports_transactions);
        assert!(!capabilities.supports_txn_capable);

        let reporting_only = HelloResponse {
            supports_txn_capable: true,
            ..Default::default()
        };
        let capabilities = SidecarCapabilities::from(&reporting_only);
        assert!(!capabilities.supports_transactions);
        assert!(capabilities.supports_txn_capable);

        assert!(!SidecarCapabilities::from(&HelloResponse::default()).supports_transactions);
    }

    #[test]
    fn handshake_advertises_supports_transactions() {
        let reply = HelloResponse {
            version: PROTOCOL_VERSION,
            supports_transactions: true,
            ..Default::default()
        };
        let (sidecar, host_hello) = handshake_with_hello(reply);
        assert!(
            host_hello.supports_transactions,
            "the host advertises the request bit on every hello"
        );
        assert!(sidecar.capabilities().supports_transactions);
    }

    #[test]
    fn sidecar_capabilities_copies_supports_user_name() {
        let hello = HelloResponse {
            supports_user_name: true,
            ..Default::default()
        };
        assert!(SidecarCapabilities::from(&hello).supports_user_name);
        assert!(!SidecarCapabilities::from(&HelloResponse::default()).supports_user_name);
    }

    #[test]
    fn handshake_records_supports_user_name() {
        let reply = HelloResponse {
            version: PROTOCOL_VERSION,
            supports_user_name: true,
            ..Default::default()
        };
        let (sidecar, _) = handshake_with_hello(reply);
        assert!(sidecar.capabilities().supports_user_name);

        let (sidecar, _) = handshake_with_hello(HelloResponse {
            version: PROTOCOL_VERSION,
            ..Default::default()
        });
        assert!(!sidecar.capabilities().supports_user_name);
    }

    /// Run the handshake against a scripted reply, returning the sidecar and the
    /// hello request the host sent.
    fn handshake_with_hello(reply: HelloResponse) -> (Sidecar, HelloRequest) {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        let session = Arc::clone(&sidecar.session);
        let host_hello = std::thread::scope(|scope| {
            let responder = scope.spawn(move || {
                let hello = requests.recv().expect("hello reaches the writer");
                let host_hello = match &hello.body {
                    Some(request::Body::Hello(request)) => *request,
                    _ => panic!("the first frame is hello"),
                };
                session.dispatch(Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id: hello.request_id,
                    body: Some(response::Body::Hello(reply)),
                });
                let alloc = requests.recv().expect("alloc_env reaches the writer");
                session.dispatch(ok_operation(alloc.request_id));
                host_hello
            });
            run_handshake(&sidecar, 0, Duration::from_millis(100)).expect("handshake");
            responder.join().expect("responder")
        });
        (sidecar, host_hello)
    }

    #[test]
    fn handshake_advertises_get_info_and_records_the_reply() {
        let reply = HelloResponse {
            version: PROTOCOL_VERSION,
            supports_get_info_advertisement: true,
            get_info_values: vec![GetInfoValue {
                info_type: u32::from(crate::odbc::SQL_GROUP_BY),
                value: Some(get_info_value::Value::Number(1)),
            }],
            ..Default::default()
        };
        let (sidecar, host_hello) = handshake_with_hello(reply);

        assert!(
            host_hello.supports_get_info_advertisement,
            "the host advertises the bit on every hello"
        );
        assert!(sidecar.capabilities().supports_get_info_advertisement);
        assert_eq!(
            sidecar.get_info_values(),
            vec![GetInfoValue {
                info_type: u32::from(crate::odbc::SQL_GROUP_BY),
                value: Some(get_info_value::Value::Number(1)),
            }]
        );
    }

    #[test]
    fn handshake_records_the_raw_list_but_clears_the_bit_when_absent() {
        let reply = HelloResponse {
            version: PROTOCOL_VERSION,
            supports_get_info_advertisement: false,
            get_info_values: vec![GetInfoValue {
                info_type: u32::from(crate::odbc::SQL_GROUP_BY),
                value: Some(get_info_value::Value::Number(1)),
            }],
            ..Default::default()
        };
        let (sidecar, _) = handshake_with_hello(reply);

        assert!(!sidecar.capabilities().supports_get_info_advertisement);
        assert_eq!(
            sidecar.get_info_values().len(),
            1,
            "the raw list is kept for the environment gate"
        );
    }

    #[test]
    fn handshake_records_the_advertised_enumeration_bit() {
        let (sidecar, host_advertised) = handshake_with(true);

        assert!(host_advertised);
        assert!(
            sidecar.capabilities().supports_enumeration,
            "the sidecar-advertised bit is recorded"
        );
    }

    #[test]
    fn handshake_advertises_and_records_bulk_operations() {
        let reply = HelloResponse {
            version: PROTOCOL_VERSION,
            supports_static_cursor: true,
            supports_bulk_operations: true,
            ..Default::default()
        };
        let (sidecar, host_hello) = handshake_with_hello(reply);

        assert!(
            host_hello.supports_bulk_operations,
            "the host advertises the bulk request bit on every hello (field 18)"
        );
        assert!(
            sidecar.capabilities().supports_bulk_operations,
            "the sidecar-advertised bulk bit is recorded (field 25)"
        );
        assert!(sidecar.capabilities().bulk_read());
        assert!(!sidecar.capabilities().bulk_write());
    }

    #[test]
    fn a_request_with_no_deadline_waits_for_a_late_response() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));

        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let request = requests.recv().expect("the request reaches the writer");
                // Longer than the small deadline the other tests use, so a
                // substituted private default would have failed this request.
                std::thread::sleep(Duration::from_millis(100));
                session.dispatch(ok_operation(request.request_id));
            });

            sidecar
                .request(1, request::Body::AllocEnv(AllocEnvRequest {}), None)
                .expect("no deadline waits for the reply")
        });

        assert!(matches!(body, response::Body::Operation(_)));
        assert_eq!(aborts.load(Ordering::SeqCst), 0, "nothing aborted");
        assert!(!sidecar.session.is_dead());
    }

    #[test]
    fn a_request_deadline_aborts_the_request_and_keeps_the_session_alive() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) = test_sidecar(Arc::clone(&aborts));

        let body = request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id: 7,
            auth: None,
        });
        let error = match sidecar.request(1, body, Some(Duration::from_millis(20))) {
            Ok(_) => panic!("an unanswered request must time out"),
            Err(error) => error,
        };

        assert!(matches!(error, IpcError::Timeout { .. }));
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the deadline aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed deadline must not kill the session"
        );
        assert!(sidecar.session.pending_is_empty());
        assert!(sidecar.session.in_flight_is_none());
    }

    #[test]
    fn a_cancel_ack_deadline_aborts_through_the_seam() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, _requests) = test_sidecar(Arc::clone(&aborts));
        install_capabilities(&sidecar, |caps| caps.supports_cancel = true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 1,
            connection_id: Some(7),
            statement_id: None,
            deadline: Some(Instant::now() + Duration::from_millis(20)),
        });

        let outcome = sidecar.cancel(2, CancelTarget::Connection(7));

        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(crate::odbc::ffi::cancel_sql_state(&outcome), Some("08001"));
        assert!(sidecar.session.pending_is_empty());
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the missed acknowledgement aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed acknowledgement must not kill the session"
        );
    }

    #[test]
    fn a_statement_cancel_sends_the_in_flight_request_id() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        install_capabilities(&sidecar, |caps| caps.supports_cancel = true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 41,
            connection_id: Some(7),
            statement_id: Some(9),
            deadline: Some(Instant::now() + Duration::from_millis(20)),
        });

        let outcome = sidecar.cancel(
            2,
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        );

        assert_eq!(outcome, CancelOutcome::Transport);
        assert_eq!(crate::odbc::ffi::cancel_sql_state(&outcome), Some("08001"));
        let sent = requests
            .recv()
            .expect("the cancel frame reaches the writer");
        match &sent.body {
            Some(request::Body::Cancel(cancel)) => {
                assert_eq!(cancel.target_request_id, 41);
            }
            other => panic!("expected a cancel frame, got {other:?}"),
        }
        assert_eq!(
            aborts.load(Ordering::SeqCst),
            1,
            "the missed acknowledgement aborts exactly once through the seam"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a missed statement acknowledgement must not kill the session"
        );
    }

    #[test]
    fn a_concurrent_statement_cancel_is_advisory_and_writes_no_frame() {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        install_capabilities(&sidecar, |caps| caps.supports_cancel = true);
        sidecar.session.publish_in_flight(InFlight {
            request_id: 41,
            connection_id: Some(7),
            statement_id: Some(9),
            deadline: Some(Instant::now() + Duration::from_millis(20)),
        });

        let _slot = sidecar
            .session
            .try_cancel_slot()
            .expect("the first cancel takes the slot");
        let outcome = sidecar.cancel(
            2,
            CancelTarget::Statement {
                connection_id: 7,
                statement_id: 9,
            },
        );

        assert_eq!(outcome, CancelOutcome::NoOperation);
        assert!(
            requests.try_recv().is_err(),
            "a concurrent cancel writes no frame"
        );
        assert_eq!(aborts.load(Ordering::SeqCst), 0);
    }

    // ---- Mid-session OAuth2 refresh (ADR 0009 decision 6) ----

    struct TransportGuard;

    impl Drop for TransportGuard {
        fn drop(&mut self) {
            let _ = http::take_scripted_transport();
        }
    }

    fn scripted(mode: TokenMode) -> TransportGuard {
        let _ = http::take_scripted_transport();
        let _ = http::install_scripted_transport(ScriptedTransport::new().token(mode));
        TransportGuard
    }

    fn operation_reply(request_id: u64, success: bool, sql_state: &str) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success,
                    sql_state: sql_state.to_owned(),
                    error_message: String::new(),
                    ..Default::default()
                },
            )),
        }
    }

    fn refresh_reply(request_id: u64, success: bool, sql_state: &str) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::RefreshAuth(
                flex_odbc_proto::RefreshAuthResponse {
                    success,
                    sql_state: sql_state.to_owned(),
                    error_message: String::new(),
                    diagnostics: Vec::new(),
                },
            )),
        }
    }

    fn exec_body() -> request::Body {
        request::Body::ExecDirect(flex_odbc_proto::ExecDirectRequest {
            connection_id: 7,
            statement_id: 9,
            query: "SELECT 1".to_owned(),
            ..Default::default()
        })
    }

    fn free_stmt_body() -> request::Body {
        request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
            connection_id: 7,
            statement_id: 9,
        })
    }

    fn refresh_context(unique: &str, access: &str, refresh: Option<&str>) -> Arc<RefreshContext> {
        let text = format!("OAuth2AccessToken={access}");
        let provider = flex_odbc_proto::OAuth2Provider {
            default_client_id: format!("client-{unique}"),
            token_endpoint: format!("https://token-{unique}.invalid/token"),
            http_timeout_ms: 1000,
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse(&text).expect("connection string"),
        )
        .expect("config");
        Arc::new(RefreshContext::new(
            config,
            Some(format!("https://token-{unique}.invalid/token")),
            None,
            Secret::new(access.to_owned()),
            refresh.map(|token| Secret::new(token.to_owned())),
            String::new(),
            Seams::capture(),
        ))
    }

    fn operation_state(body: &response::Body) -> &str {
        match body {
            response::Body::Operation(operation) => operation.sql_state.as_str(),
            response::Body::GetInfo(reply) => reply.sql_state.as_str(),
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    /// Run one request that gets a single reply and prove no refresh frame is
    /// written. Returns the reply the caller surfaced.
    fn no_refresh(
        supports: bool,
        success: bool,
        sql_state: &str,
        refresh: Option<&RefreshContext>,
    ) -> response::Body {
        let aborts = Arc::new(AtomicUsize::new(0));
        let (sidecar, requests) = test_sidecar(Arc::clone(&aborts));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = supports);
        let next = AtomicU64::new(1);
        let state = sql_state.to_owned();
        let (result, requests) = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let request = requests.recv().expect("the request reaches the writer");
                session.dispatch(operation_reply(request.request_id, success, &state));
                requests
            });
            let result = sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_millis(500)),
                    refresh,
                )
                .expect("the original reply is surfaced");
            (result, handle.join().expect("responder"))
        });
        assert!(
            requests.try_recv().is_err(),
            "no refresh_auth frame may be written"
        );
        result
    }

    #[test]
    fn refresh_triggers_only_on_28000_for_an_oauth2_connection_with_the_capability() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("trigger", "trigger-access", Some("trigger-refresh"));

        // A 28000 on an OAuth2 operation with the capability refreshes.
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let saw_refresh = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh");
                let saw = matches!(refresh.body, Some(request::Body::RefreshAuth(_)));
                session.dispatch(refresh_reply(refresh.request_id, true, ""));
                let retry = requests.recv().expect("retry");
                session.dispatch(operation_reply(retry.request_id, true, ""));
                saw
            });
            sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("retry succeeds");
            handle.join().expect("responder")
        });
        assert!(saw_refresh, "a 28000 must send refresh_auth");

        // A non-OAuth2 family surfaces 28000.
        assert_eq!(
            operation_state(&no_refresh(true, false, "28000", None)),
            "28000"
        );
        // A missing capability surfaces 28000.
        assert_eq!(
            operation_state(&no_refresh(false, false, "28000", Some(&context))),
            "28000"
        );
        // Another SQLSTATE surfaces unchanged.
        assert_eq!(
            operation_state(&no_refresh(true, false, "HY000", Some(&context))),
            "HY000"
        );
    }

    #[test]
    fn refresh_request_carries_only_the_access_token() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("frame", "frame-access", Some("frame-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh");
                match &refresh.body {
                    Some(request::Body::RefreshAuth(refresh)) => {
                        assert_eq!(refresh.connection_id, 7);
                        let auth = refresh.auth.as_ref().expect("OAuth2Auth");
                        assert!(!auth.access_token.is_empty());
                        assert_eq!(auth.token_type, "Bearer");
                        assert!(
                            !auth.access_token.contains("frame-refresh"),
                            "the frame must not carry the refresh token"
                        );
                    }
                    other => panic!("expected refresh_auth, got {other:?}"),
                }
                session.dispatch(refresh_reply(refresh.request_id, true, ""));
                let retry = requests.recv().expect("retry");
                session.dispatch(operation_reply(retry.request_id, true, ""));
            });
            sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("retry succeeds");
        });
    }

    /// One `Instant` computed at entry covers the first request and the
    /// `refresh_auth` stage. A per-stage re-arm would spend the attribute
    /// twice and take roughly twice as long.
    #[test]
    fn one_absolute_deadline_covers_the_first_request_and_the_refresh_stage() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("single-deadline", "sd-access", Some("sd-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let (result, elapsed) = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                // Bounded receives keep a red run terminating: if the seam
                // panics before the first frame, the responder returns.
                let Ok(first) = requests.recv_timeout(Duration::from_secs(2)) else {
                    return;
                };
                // Spend 300 ms of the 400 ms entry deadline on the first
                // request, then withhold the refresh reply.
                std::thread::sleep(Duration::from_millis(300));
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                drop(requests.recv_timeout(Duration::from_secs(2)));
            });
            let started = Instant::now();
            let result = sidecar.request_with_refresh_until(
                &next,
                7,
                exec_body(),
                Some(Instant::now() + Duration::from_millis(400)),
                Some(&context),
            );
            (result, started.elapsed())
        });
        assert!(
            elapsed < Duration::from_millis(550),
            "a multi-stage operation must consume one deadline; took {elapsed:?}"
        );
        match result {
            Err(IpcError::Timeout { .. }) => {}
            Ok(body) => assert_eq!(
                operation_state(&body),
                "08S01",
                "the refresh-stage mapping is unchanged"
            ),
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    /// A notification-only teardown frame never waits for the slot: it is
    /// deferred while another request holds it and written when the slot frees.
    #[test]
    fn a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let held = sidecar.session.request_slot();

        let started = Instant::now();
        let outcome = sidecar.notify(
            1,
            free_stmt_body(),
            Some(Instant::now() + Duration::from_secs(1)),
            "free_stmt",
            Box::new(|_, _| {}),
        );
        assert_eq!(
            outcome,
            NotifyOutcome::Deferred,
            "a busy slot defers the notice instead of waiting"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the deferred notice took {:?}",
            started.elapsed()
        );
        assert!(
            requests.try_recv().is_err(),
            "a deferred notice writes nothing while the slot is busy"
        );
        drop(held);

        std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let deferred = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the deferred free_stmt is written first");
                assert!(
                    matches!(deferred.body, Some(request::Body::FreeStmt(_))),
                    "the deferred notice precedes the next request"
                );
                let exec = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the next request reaches the writer");
                session.dispatch(ok_operation(exec.request_id));
            });
            sidecar
                .request(2, exec_body(), Some(Duration::from_secs(2)))
                .expect("the next request completes");
        });
    }

    /// A successful deferred write reports success to its owner, so a pending
    /// resend orphan can be cleared without waiting for another resend.
    #[test]
    fn a_successful_deferred_write_reports_success_to_its_reporter() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let held = sidecar.session.request_slot();
        let succeeded = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicUsize::new(0));
        let on_success = Arc::clone(&succeeded);
        let on_failure = Arc::clone(&failed);

        let outcome = sidecar.notify(
            1,
            free_stmt_body(),
            Some(Instant::now() + Duration::from_secs(1)),
            "free_stmt",
            Box::new(move |_frame, error| match error {
                None => {
                    on_success.fetch_add(1, Ordering::SeqCst);
                }
                Some(_) => {
                    on_failure.fetch_add(1, Ordering::SeqCst);
                }
            }),
        );
        assert_eq!(outcome, NotifyOutcome::Deferred);
        assert_eq!(succeeded.load(Ordering::SeqCst), 0);
        assert!(
            requests.try_recv().is_err(),
            "a deferred notice writes nothing while the slot is busy"
        );
        drop(held);

        sidecar.flush_deferred();
        assert_eq!(
            succeeded.load(Ordering::SeqCst),
            1,
            "a successful deferred write reports success to its owner once"
        );
        assert_eq!(failed.load(Ordering::SeqCst), 0);
        let deferred = requests
            .try_recv()
            .expect("the deferred notice was written");
        assert!(
            matches!(&deferred.body, Some(request::Body::FreeStmt(_))),
            "the deferred notice was written"
        );
    }

    /// A failed teardown send is a value, not a silently discarded result: the
    /// writer is closed, so `notify` reports `Failed` and the caller can record
    /// the leaked server state.
    #[test]
    fn a_failed_teardown_send_reports_failed() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        // Closing the writer receiver makes every subsequent frame fail.
        drop(requests);

        let started = Instant::now();
        let outcome = sidecar.notify(
            1,
            free_stmt_body(),
            Some(Instant::now() + Duration::from_secs(1)),
            "free_stmt",
            Box::new(|_, _| {}),
        );
        assert!(
            matches!(outcome, NotifyOutcome::Failed(_)),
            "a closed writer must report a failed teardown send, got {outcome:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the failed send took {:?}",
            started.elapsed()
        );
    }

    /// A deferred teardown notice whose write fails when the slot frees records
    /// the same `08S01` diagnostic on the environment that queued it; a
    /// successful deferred write records nothing.
    #[test]
    fn a_failed_deferred_teardown_notice_records_08s01_on_the_environment() {
        // Failure case: the writer closes before the deferred notice flushes.
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let session = Arc::clone(&sidecar.session);
        let (env, dbc, sidecar) = environment_with_test_sidecar(sidecar);
        let held = session.request_slot();
        let outcome = env.notify(
            "free_stmt",
            &dbc,
            |connection_id| {
                request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                    connection_id,
                    statement_id: 9,
                })
            },
            Some(Duration::from_secs(1)),
        );
        assert_eq!(
            outcome,
            NotifyOutcome::Deferred,
            "a busy slot defers the notice instead of waiting"
        );
        drop(requests);
        drop(held);
        // The following request takes the slot and flushes the deferred notice
        // first; its write fails because the writer receiver is gone.
        assert!(matches!(
            sidecar.request(2, exec_body(), Some(Duration::from_secs(2))),
            Err(IpcError::Closed)
        ));
        let records = env.diags().records();
        assert_eq!(
            records.len(),
            1,
            "one failed deferred notice records one diagnostic"
        );
        assert_eq!(records[0].state_str(), "08S01");
        assert_eq!(records[0].native_error, 0);
        assert!(
            records[0].message.contains("free_stmt"),
            "the record names the frame: {}",
            records[0].message
        );
        assert!(
            records[0].message.contains(&IpcError::Closed.to_string()),
            "the record names the error: {}",
            records[0].message
        );

        // Success case: the writer stays alive, the deferred frame precedes the
        // next frame, and the environment records nothing.
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let session = Arc::clone(&sidecar.session);
        let (env, dbc, sidecar) = environment_with_test_sidecar(sidecar);
        let held = session.request_slot();
        let outcome = env.notify(
            "free_stmt",
            &dbc,
            |connection_id| {
                request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                    connection_id,
                    statement_id: 9,
                })
            },
            Some(Duration::from_secs(1)),
        );
        assert_eq!(outcome, NotifyOutcome::Deferred);
        drop(held);
        std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let deferred = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the deferred free_stmt is written first");
                assert!(
                    matches!(deferred.body, Some(request::Body::FreeStmt(_))),
                    "the deferred notice precedes the next request"
                );
                let exec = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the next request reaches the writer");
                session.dispatch(ok_operation(exec.request_id));
            });
            sidecar
                .request(2, exec_body(), Some(Duration::from_secs(2)))
                .expect("the next request completes");
        });
        assert!(
            env.diags().is_empty(),
            "a successful deferred write records nothing"
        );
    }

    /// A notice deferred while a real request holds the slot is written when
    /// that request releases the slot, with no later request or notice.
    #[test]
    fn a_deferred_notice_is_written_when_the_in_flight_request_releases_the_slot() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let session = Arc::clone(&sidecar.session);
        std::thread::scope(|scope| {
            let request_sidecar = &sidecar;
            let handle = scope.spawn(move || {
                request_sidecar.request(2, exec_body(), Some(Duration::from_secs(2)))
            });
            let exec = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the request reaches the writer");
            let outcome = sidecar.notify(
                1,
                free_stmt_body(),
                Some(Instant::now() + Duration::from_secs(1)),
                "free_stmt",
                Box::new(|_, _| {}),
            );
            assert_eq!(
                outcome,
                NotifyOutcome::Deferred,
                "a busy slot defers the notice instead of waiting"
            );
            assert!(
                requests.try_recv().is_err(),
                "a deferred notice writes nothing while the request holds the slot"
            );
            session.dispatch(ok_operation(exec.request_id));
            handle
                .join()
                .expect("request thread")
                .expect("request completes");
            let deferred = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the deferred notice is written when the slot frees");
            assert!(
                matches!(deferred.body, Some(request::Body::FreeStmt(_))),
                "the deferred notice is written with no later request or notice"
            );
        });
    }

    /// Two notices deferred behind one request are written in FIFO queue order
    /// as soon as the request releases the slot.
    #[test]
    fn deferred_notices_are_written_in_fifo_order_when_the_slot_frees() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let session = Arc::clone(&sidecar.session);
        std::thread::scope(|scope| {
            let request_sidecar = &sidecar;
            let handle = scope.spawn(move || {
                request_sidecar.request(3, exec_body(), Some(Duration::from_secs(2)))
            });
            let exec = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the request reaches the writer");
            for statement_id in [9, 10] {
                let outcome = sidecar.notify(
                    statement_id,
                    request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                        connection_id: 7,
                        statement_id,
                    }),
                    Some(Instant::now() + Duration::from_secs(1)),
                    "free_stmt",
                    Box::new(|_, _| {}),
                );
                assert_eq!(outcome, NotifyOutcome::Deferred);
            }
            assert!(requests.try_recv().is_err());
            session.dispatch(ok_operation(exec.request_id));
            handle
                .join()
                .expect("request thread")
                .expect("request completes");
            for expected in [9, 10] {
                let deferred = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the deferred notice is written when the slot frees");
                match &deferred.body {
                    Some(request::Body::FreeStmt(free)) => {
                        assert_eq!(free.statement_id, expected, "deferred notices stay FIFO")
                    }
                    other => panic!("expected free_stmt, got {other:?}"),
                }
            }
        });
    }

    /// A deferred notice whose write fails on slot release records `08S01` on
    /// the environment that queued it; a successful deferred write on slot
    /// release records nothing.
    #[test]
    fn a_deferred_write_on_slot_release_reports_failure_and_success_records_nothing() {
        // Failure case: the writer closes while the request holds the slot.
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let (env, dbc, sidecar) = environment_with_test_sidecar(sidecar);
        let session = Arc::clone(&sidecar.session);
        std::thread::scope(|scope| {
            let request_sidecar = Arc::clone(&sidecar);
            let handle = scope.spawn(move || {
                request_sidecar.request(2, exec_body(), Some(Duration::from_secs(2)))
            });
            let exec = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the request reaches the writer");
            let outcome = env.notify(
                "free_stmt",
                &dbc,
                |connection_id| {
                    request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                        connection_id,
                        statement_id: 9,
                    })
                },
                Some(Duration::from_secs(1)),
            );
            assert_eq!(
                outcome,
                NotifyOutcome::Deferred,
                "a busy slot defers the notice instead of waiting"
            );
            drop(requests);
            session.dispatch(ok_operation(exec.request_id));
            handle
                .join()
                .expect("request thread")
                .expect("the in-flight request completes before the deferred flush");
        });
        let records = env.diags().records();
        assert_eq!(
            records.len(),
            1,
            "one failed deferred notice records one diagnostic"
        );
        assert_eq!(records[0].state_str(), "08S01");
        assert_eq!(records[0].native_error, 0);
        assert!(
            records[0].message.contains("free_stmt"),
            "the record names the frame: {}",
            records[0].message
        );
        assert!(
            records[0].message.contains(&IpcError::Closed.to_string()),
            "the record names the error: {}",
            records[0].message
        );

        // Success case: the writer stays alive and the environment records
        // nothing.
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let (env, dbc, sidecar) = environment_with_test_sidecar(sidecar);
        let session = Arc::clone(&sidecar.session);
        std::thread::scope(|scope| {
            let request_sidecar = Arc::clone(&sidecar);
            let handle = scope.spawn(move || {
                request_sidecar.request(2, exec_body(), Some(Duration::from_secs(2)))
            });
            let exec = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the request reaches the writer");
            let outcome = env.notify(
                "free_stmt",
                &dbc,
                |connection_id| {
                    request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                        connection_id,
                        statement_id: 9,
                    })
                },
                Some(Duration::from_secs(1)),
            );
            assert_eq!(outcome, NotifyOutcome::Deferred);
            session.dispatch(ok_operation(exec.request_id));
            handle
                .join()
                .expect("request thread")
                .expect("request completes");
            let deferred = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the deferred notice is written when the slot frees");
            assert!(
                matches!(deferred.body, Some(request::Body::FreeStmt(_))),
                "the deferred notice is written with no later request"
            );
        });
        assert!(
            env.diags().is_empty(),
            "a successful deferred write records nothing"
        );
    }

    /// A deferred queue at its cap drops the oldest notice, reports it with a
    /// protocol error naming the cap, and keeps the newest notices in FIFO order.
    #[test]
    fn deferred_queue_cap_drops_oldest_and_reports_it() {
        type Report = (usize, String, Option<(String, bool)>);
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let held = sidecar.session.request_slot();
        let log: Arc<Mutex<Vec<Report>>> = Arc::new(Mutex::new(Vec::new()));
        for statement_id in 0..=MAX_DEFERRED_NOTICES {
            let log = Arc::clone(&log);
            let outcome = sidecar.notify(
                statement_id as u64 + 1,
                request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                    connection_id: 7,
                    statement_id: statement_id as u64,
                }),
                Some(Instant::now() + Duration::from_secs(1)),
                "free_stmt",
                Box::new(move |frame, error| {
                    lock(&log).push((
                        statement_id,
                        frame.to_owned(),
                        error.map(|error| {
                            (error.to_string(), matches!(error, IpcError::Protocol(_)))
                        }),
                    ));
                }),
            );
            assert_eq!(
                outcome,
                NotifyOutcome::Deferred,
                "a busy slot defers every notice, including the dropped one"
            );
        }
        assert_eq!(
            lock(&sidecar.deferred).len(),
            MAX_DEFERRED_NOTICES,
            "the deferred queue is capped"
        );

        let entries = lock(&log).clone();
        assert_eq!(
            entries.len(),
            1,
            "only the dropped notice is reported before the flush"
        );
        let (index, frame, error) = &entries[0];
        assert_eq!(*index, 0, "the oldest notice is the dropped one");
        assert_eq!(frame, "free_stmt");
        let (message, is_protocol) = error.as_ref().expect("the dropped notice reports an error");
        assert!(*is_protocol, "the dropped notice reports a protocol error");
        assert!(
            message.contains("cap 64"),
            "the error names the cap: {message}"
        );
        assert!(
            message.contains("dropped"),
            "the error says the notice was dropped: {message}"
        );

        drop(held);
        sidecar.flush_deferred();
        for expected in 1..=MAX_DEFERRED_NOTICES {
            let written = requests
                .recv_timeout(Duration::from_secs(2))
                .expect("the deferred notice is written");
            match &written.body {
                Some(request::Body::FreeStmt(free)) => assert_eq!(
                    free.statement_id, expected as u64,
                    "the remaining notices stay FIFO"
                ),
                other => panic!("expected free_stmt, got {other:?}"),
            }
        }
        assert!(
            requests.try_recv().is_err(),
            "only the capped notices are written"
        );

        let entries = lock(&log).clone();
        assert_eq!(
            entries.len(),
            MAX_DEFERRED_NOTICES + 1,
            "every notice is reported exactly once"
        );
        for expected in 1..=MAX_DEFERRED_NOTICES {
            let matching: Vec<_> = entries
                .iter()
                .filter(|(index, _, _)| *index == expected)
                .collect();
            assert_eq!(matching.len(), 1, "notice {expected} is reported once");
            assert_eq!(matching[0].1, "free_stmt");
            assert!(
                matching[0].2.is_none(),
                "a successful deferred write reports success for notice {expected}"
            );
        }
        assert_eq!(
            entries.iter().filter(|(index, _, _)| *index == 0).count(),
            1,
            "the dropped reporter is not called again"
        );
    }

    /// A notice dropped at the queue cap records one `08S01` diagnostic on the
    /// environment through the existing reporter path.
    #[test]
    fn dropped_deferred_notice_records_08s01_on_the_environment() {
        let (sidecar, _requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        let session = Arc::clone(&sidecar.session);
        let (env, dbc, sidecar) = environment_with_test_sidecar(sidecar);
        let held = session.request_slot();
        for statement_id in 0..=MAX_DEFERRED_NOTICES {
            let outcome = env.notify(
                "free_stmt",
                &dbc,
                |connection_id| {
                    request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                        connection_id,
                        statement_id: statement_id as u64,
                    })
                },
                Some(Duration::from_secs(1)),
            );
            assert_eq!(
                outcome,
                NotifyOutcome::Deferred,
                "a busy slot defers every notice, including the dropped one"
            );
        }
        assert_eq!(
            lock(&sidecar.deferred).len(),
            MAX_DEFERRED_NOTICES,
            "the deferred queue is capped"
        );
        let records = env.diags().records();
        assert_eq!(
            records.len(),
            1,
            "the dropped notice records one diagnostic"
        );
        assert_eq!(records[0].state_str(), "08S01");
        assert_eq!(records[0].native_error, 0);
        let message = &records[0].message;
        assert!(
            message.contains("free_stmt"),
            "the record names the dropped frame: {message}"
        );
        assert!(
            message.contains("cap 64"),
            "the record names the cap: {message}"
        );
        assert!(
            message.contains("dropped"),
            "the record says the notice was dropped: {message}"
        );
        drop(held);
    }

    #[test]
    fn refresh_without_a_refresh_token_is_28000_and_sends_no_frame() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("no-token", "no-token-access", None);
        let body = no_refresh(true, false, "28000", Some(&context));
        assert_eq!(operation_state(&body), "28000");
    }

    #[test]
    fn refresh_then_retry_once_and_a_second_28000_is_surfaced() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("twice", "twice-access", Some("twice-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let (body, frames) = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh");
                session.dispatch(refresh_reply(refresh.request_id, true, ""));
                let retry = requests.recv().expect("retry");
                session.dispatch(operation_reply(retry.request_id, false, "28000"));
                let mut frames = 3;
                if requests.recv_timeout(Duration::from_millis(200)).is_ok() {
                    frames += 1;
                }
                frames
            });
            let body = sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("the second 28000 is surfaced");
            (body, handle.join().expect("responder"))
        });
        assert_eq!(operation_state(&body), "28000");
        assert_eq!(frames, 3, "exactly one refresh and one retry");
    }

    #[test]
    fn proactive_expiry_does_not_trigger_a_refresh() {
        let context = refresh_context("expiry", "expiry-access", Some("expiry-refresh"));
        let body = no_refresh(true, true, "", Some(&context));
        assert!(matches!(body, response::Body::Operation(op) if op.success));
    }

    #[test]
    fn refresh_is_not_attempted_when_the_sidecar_lacks_the_capability() {
        let context = refresh_context("no-cap", "no-cap-access", Some("no-cap-refresh"));
        let body = no_refresh(false, false, "28000", Some(&context));
        assert_eq!(operation_state(&body), "28000");
    }

    #[test]
    fn no_refresh_is_attempted_after_disconnect() {
        // A disconnect clears the connection's refresh context, so the
        // operation sees `None`.
        let body = no_refresh(true, false, "28000", None);
        assert_eq!(operation_state(&body), "28000");
    }

    #[test]
    fn malformed_refresh_reply_is_hy000() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("malformed", "malformed-access", Some("malformed-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh");
                session.dispatch(ok_operation(refresh.request_id));
            });
            sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("malformed reply")
        });
        assert_eq!(operation_state(&body), "HY000");
    }

    #[test]
    fn sidecar_refresh_rejection_surfaces_the_reply_sql_state() {
        let _guard = scripted(TokenMode::Success);
        for sql_state in ["08003", "HY000", "28000"] {
            let context = refresh_context(
                &format!("reject-{sql_state}"),
                "reject-access",
                Some("reject-refresh"),
            );
            let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
            install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
            let next = AtomicU64::new(1);
            let state = sql_state.to_owned();
            let body = std::thread::scope(|scope| {
                let session = Arc::clone(&sidecar.session);
                scope.spawn(move || {
                    let first = requests.recv().expect("original");
                    session.dispatch(operation_reply(first.request_id, false, "28000"));
                    let refresh = requests.recv().expect("refresh");
                    session.dispatch(refresh_reply(refresh.request_id, false, &state));
                });
                sidecar
                    .request_with_refresh(
                        &next,
                        7,
                        exec_body(),
                        Some(Duration::from_secs(2)),
                        Some(&context),
                    )
                    .expect("rejection is surfaced")
            });
            assert_eq!(operation_state(&body), sql_state);
        }
    }

    #[test]
    fn refresh_transport_failure_is_08s01_and_kills_the_sidecar() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("transport", "transport-access", Some("transport-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let _refresh = requests.recv().expect("refresh");
                // Never reply: the host's deadline fires.
            });
            sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_millis(200)),
                    Some(&context),
                )
                .expect("a transport failure is synthesized")
        });
        assert_eq!(operation_state(&body), "08S01");
        assert!(
            sidecar.session_is_dead(),
            "a missed refresh deadline kills the sidecar"
        );
    }

    #[test]
    fn cancel_during_refresh_returns_hy008_and_suppresses_the_retry() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("cancel", "cancel-access", Some("cancel-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let (body, frames) = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh");
                // The server SDK answers a canceled held call with HY008.
                session.dispatch(operation_reply(refresh.request_id, false, "HY008"));
                let mut frames = 2;
                if requests.recv_timeout(Duration::from_millis(200)).is_ok() {
                    frames += 1;
                }
                frames
            });
            let body = sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("cancel is surfaced");
            (body, handle.join().expect("responder"))
        });
        assert_eq!(operation_state(&body), "HY008");
        assert_eq!(frames, 2, "a canceled refresh is not retried");
    }

    #[test]
    fn cancel_between_the_token_post_and_the_refresh_frame_sends_no_frame_and_returns_hy008() {
        let _ = http::take_scripted_transport();
        let signal: Arc<std::sync::OnceLock<Arc<RefreshContext>>> =
            Arc::new(std::sync::OnceLock::new());
        let signal_for_callback = Arc::clone(&signal);
        let _ = http::install_scripted_transport(ScriptedTransport::new().after_token_post(
            move || {
                assert!(
                    signal_for_callback
                        .get()
                        .expect("context installed")
                        .signal_host_work(),
                    "the acquisition window is open after the POST"
                );
            },
        ));
        let _guard = TransportGuard;
        let context = Arc::new(refresh_context(
            "post-cancel",
            "post-cancel-access",
            Some("post-cancel-refresh"),
        ));
        signal.set(Arc::clone(&context)).expect("context set once");
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                assert!(
                    requests.recv_timeout(Duration::from_millis(300)).is_err(),
                    "a cancel after the POST suppresses the refresh_auth frame"
                );
            });
            let body = sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("the cancel is surfaced");
            handle.join().expect("responder");
            body
        });
        assert_eq!(operation_state(&body), "HY008");
    }

    #[test]
    fn cancel_between_the_refresh_frame_and_the_retry_suppresses_the_retry_and_returns_hy008() {
        let _guard = scripted(TokenMode::Success);
        let context = Arc::new(refresh_context(
            "retry-cancel",
            "retry-cancel-access",
            Some("retry-cancel-refresh"),
        ));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let body = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let signal = Arc::clone(&context);
            let handle = scope.spawn(move || {
                let first = requests.recv().expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests.recv().expect("refresh_auth");
                // A DBC cancel wins after the frame and before the retry.
                assert!(
                    signal.signal_host_work(),
                    "the acquisition window spans the refresh frame"
                );
                session.dispatch(refresh_reply(refresh.request_id, true, ""));
                assert!(
                    requests.recv_timeout(Duration::from_millis(300)).is_err(),
                    "a cancel after the frame suppresses the retry"
                );
            });
            let body = sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("the cancel is surfaced");
            handle.join().expect("responder");
            body
        });
        assert_eq!(operation_state(&body), "HY008");
    }

    #[test]
    fn refresh_diagnostic_never_includes_the_access_token() {
        let _guard = scripted(TokenMode::InvalidGrant);
        let context = refresh_context(
            "sentinel",
            "sentinel-access-token",
            Some("sentinel-refresh-token"),
        );
        assert!(!format!("{context:?}").contains("sentinel-access-token"));
        assert!(!format!("{context:?}").contains("sentinel-refresh-token"));

        let body = no_refresh(true, false, "28000", Some(&context));
        let message = match &body {
            response::Body::Operation(operation) => operation.error_message.clone(),
            other => panic!("expected an operation reply, got {other:?}"),
        };
        assert_eq!(operation_state(&body), "28000");
        assert!(!message.contains("sentinel-access-token"), "{message}");
        assert!(!message.contains("sentinel-refresh-token"), "{message}");
    }

    #[test]
    fn describe_param_28000_does_not_trigger_a_refresh() {
        let context = refresh_context("describe", "describe-access", Some("describe-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let body = request::Body::DescribeParam(flex_odbc_proto::DescribeParamRequest {
            connection_id: 7,
            statement_id: 9,
            parameter_number: 1,
        });
        let (result, requests) = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let request = requests.recv().expect("describe_param");
                session.dispatch(Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id: request.request_id,
                    body: Some(response::Body::DescribeParam(DescribeParamResponse {
                        success: false,
                        sql_state: "28000".to_owned(),
                        error_message: String::new(),
                        parameter: None,
                        diagnostics: Vec::new(),
                    })),
                });
                requests
            });
            let result = sidecar
                .request_with_refresh(&next, 7, body, Some(Duration::from_secs(2)), Some(&context))
                .expect("describe_param reply");
            (result, handle.join().expect("responder"))
        });
        assert!(
            requests.try_recv().is_err(),
            "describe_param is not a refresh trigger"
        );
        match result {
            response::Body::DescribeParam(reply) => {
                assert!(!reply.success);
                assert_eq!(reply.sql_state, "28000");
            }
            other => panic!("expected describe_param, got {other:?}"),
        }
    }

    #[test]
    fn a_data_request_without_a_refresh_context_clones_no_body() {
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let result = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let request = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("the request reaches the writer");
                session.dispatch(operation_reply(request.request_id, false, "28000"));
            });
            let result = sidecar
                .request_with_refresh(&next, 7, exec_body(), Some(Duration::from_secs(2)), None)
                .expect("the original reply is surfaced");
            handle.join().expect("responder");
            result
        });
        assert_eq!(operation_state(&result), "28000");
        assert_eq!(
            sidecar.refresh_clone_count(),
            0,
            "a request with no refresh context is never cloned"
        );
    }

    #[test]
    fn a_refresh_retry_clones_the_body_once() {
        let _guard = scripted(TokenMode::Success);
        let context = refresh_context("clone-once", "clone-access", Some("clone-refresh"));
        let (sidecar, requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        install_capabilities(&sidecar, |caps| caps.supports_auth_refresh = true);
        let next = AtomicU64::new(1);
        let saw_refresh = std::thread::scope(|scope| {
            let session = Arc::clone(&sidecar.session);
            let handle = scope.spawn(move || {
                let first = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("original");
                session.dispatch(operation_reply(first.request_id, false, "28000"));
                let refresh = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("refresh");
                let saw = matches!(refresh.body, Some(request::Body::RefreshAuth(_)));
                session.dispatch(refresh_reply(refresh.request_id, true, ""));
                let retry = requests
                    .recv_timeout(Duration::from_secs(2))
                    .expect("retry");
                session.dispatch(operation_reply(retry.request_id, true, ""));
                saw
            });
            sidecar
                .request_with_refresh(
                    &next,
                    7,
                    exec_body(),
                    Some(Duration::from_secs(2)),
                    Some(&context),
                )
                .expect("retry succeeds");
            handle.join().expect("responder")
        });
        assert!(saw_refresh, "a 28000 must send refresh_auth");
        assert_eq!(
            sidecar.refresh_clone_count(),
            1,
            "the retry path clones the body exactly once"
        );
    }

    #[test]
    fn capability_reads_do_not_clone_the_snapshot() {
        let names: Vec<String> = [
            "SQL_API_SQLBINDCOL",
            "SQL_API_SQLCANCEL",
            "SQL_API_SQLCONNECT",
            "SQL_API_SQLDISCONNECT",
            "SQL_API_SQLFETCH",
            "SQL_API_SQLGETINFO",
            "SQL_API_SQLPREPARE",
            "SQL_API_SQLTABLES",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let installed = SidecarCapabilities {
            supports_cancel: true,
            supports_transactions: true,
            unimplemented: FunctionBitmap::from_names(&names),
            ..SidecarCapabilities::default()
        };
        assert_eq!(installed.unimplemented.names().len(), 8);

        // An uninstalled sidecar reports the default snapshot.
        let (uninstalled, _requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        assert_eq!(uninstalled.capabilities(), SidecarCapabilities::default());

        let (sidecar, _requests) = test_sidecar(Arc::new(AtomicUsize::new(0)));
        sidecar.install_capabilities(installed.clone());
        let (snapshot, allocations) =
            crate::odbc::convert::alloc_counter::count_allocations(|| sidecar.capabilities());
        assert_eq!(
            allocations, 0,
            "Sidecar::capabilities() allocated {allocations} times"
        );
        assert_eq!(snapshot, installed, "the installed snapshot is preserved");

        // The connection forwards to the same installed snapshot without allocating.
        let (_env, dbc, _sidecar) = environment_with_test_sidecar(sidecar);
        let (connection_snapshot, allocations) =
            crate::odbc::convert::alloc_counter::count_allocations(|| dbc.capabilities());
        assert_eq!(
            allocations, 0,
            "Connection::capabilities() allocated {allocations} times"
        );
        assert_eq!(
            connection_snapshot, installed,
            "the connection sees the installed snapshot"
        );
    }

    /// A cancel that trips the queued marker after the request holds the slot
    /// but before the in-flight record is published cancels the request and
    /// writes no frame.
    #[test]
    fn cancel_before_the_in_flight_record_is_published_returns_cancelled_without_a_frame() {
        let (sidecar, requests) = Sidecar::test_stub();
        let writer = crate::session::lock(&sidecar.transport.writer);
        let (tripped, outcome) = std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                sidecar.request(
                    1,
                    request::Body::Connect(ConnectRequest {
                        connection_id: 7,
                        connection_string: String::new(),
                        auth: None,
                    }),
                    Some(Duration::from_millis(200)),
                )
            });
            let wait_until = Instant::now() + Duration::from_secs(5);
            while sidecar.session.pending_is_empty() {
                assert!(
                    Instant::now() < wait_until,
                    "the request never registered its response waiter"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let tripped = sidecar.session.cancel_queued(CancelTarget::Connection(7));
            drop(writer);
            let outcome = handle.join().expect("request thread");
            (tripped, outcome)
        });
        assert!(
            tripped,
            "the queued marker must still be registered until the in-flight record is published"
        );
        assert!(
            matches!(&outcome, Err(IpcError::Cancelled)),
            "a cancel before publish must return Cancelled; ok={}",
            outcome.is_ok()
        );
        assert!(
            requests.try_recv().is_err(),
            "a request cancelled before publish must write no frame"
        );
    }

    /// A cancel that trips a queued marker wakes the slot waiter promptly: the
    /// queued request returns Cancelled well before its deadline and writes no
    /// frame.
    #[test]
    fn queued_cancel_wakes_the_slot_waiter_and_returns_cancelled_promptly() {
        let (sidecar, requests) = Sidecar::test_stub();
        let _held = sidecar.session.request_slot();
        let (cancelled_at, outcome) = std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                sidecar.request(
                    1,
                    request::Body::Connect(ConnectRequest {
                        connection_id: 7,
                        connection_string: String::new(),
                        auth: None,
                    }),
                    Some(Duration::from_secs(10)),
                )
            });
            let wait_until = Instant::now() + Duration::from_secs(5);
            while sidecar.session.queued_is_empty() {
                assert!(
                    Instant::now() < wait_until,
                    "the request never registered its queued marker"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(
                sidecar.session.cancel_queued(CancelTarget::Connection(7)),
                "the cancel must find the queued request"
            );
            let cancelled_at = Instant::now();
            let outcome = handle.join().expect("request thread");
            (cancelled_at, outcome)
        });
        assert!(
            matches!(&outcome, Err(IpcError::Cancelled)),
            "a tripped queued marker must return Cancelled promptly; ok={}",
            outcome.is_ok()
        );
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(5),
            "the cancelled request waited {:?} instead of waking promptly",
            cancelled_at.elapsed()
        );
        assert!(
            requests.try_recv().is_err(),
            "a cancelled queued request must write no frame"
        );
    }

    /// `Sidecar::cancel` with no matching in-flight record reports success
    /// without writing a frame, trips the queued marker, and wakes the queued
    /// request promptly.
    #[test]
    fn sidecar_cancel_wakes_a_queued_request_and_reports_success() {
        let (sidecar, requests) = Sidecar::test_stub();
        install_capabilities(&sidecar, |caps| caps.supports_cancel = true);
        let _held = sidecar.session.request_slot();
        let (cancel_outcome, cancelled_at, outcome) = std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                sidecar.request(
                    1,
                    request::Body::Connect(ConnectRequest {
                        connection_id: 7,
                        connection_string: String::new(),
                        auth: None,
                    }),
                    Some(Duration::from_secs(10)),
                )
            });
            let wait_until = Instant::now() + Duration::from_secs(5);
            while sidecar.session.queued_is_empty() {
                assert!(
                    Instant::now() < wait_until,
                    "the request never registered its queued marker"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let cancel_outcome = sidecar.cancel(2, CancelTarget::Connection(7));
            let cancelled_at = Instant::now();
            let outcome = handle.join().expect("request thread");
            (cancel_outcome, cancelled_at, outcome)
        });
        assert_eq!(
            cancel_outcome,
            CancelOutcome::NoOperation,
            "a cancel with no matching in-flight record reports success without a frame"
        );
        assert!(
            matches!(&outcome, Err(IpcError::Cancelled)),
            "the cancelled queued request must return Cancelled promptly; ok={}",
            outcome.is_ok()
        );
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(5),
            "the cancelled request waited {:?} instead of waking promptly",
            cancelled_at.elapsed()
        );
        assert!(
            requests.try_recv().is_err(),
            "a cancelled queued request and its cancel must write no frame"
        );
    }

    /// `Sidecar::cancel` takes the writer lock before tripping the queued
    /// marker, so it waits for a request's publish closure and then trips the
    /// marker once the lock is released.
    #[test]
    fn cancel_waits_for_the_writer_lock_and_then_trips_the_queued_marker() {
        let (sidecar, _requests) = Sidecar::test_stub();
        install_capabilities(&sidecar, |caps| caps.supports_cancel = true);
        let queued = sidecar.session.enqueue(CancelTarget::Connection(7));
        let writer = crate::session::lock(&sidecar.transport.writer);
        std::thread::scope(|scope| {
            let (outcome_tx, outcome_rx) = std::sync::mpsc::channel();
            let sidecar_ref = &sidecar;
            let handle = scope.spawn(move || {
                let outcome = sidecar_ref.cancel(2, CancelTarget::Connection(7));
                outcome_tx.send(outcome).expect("send the cancel outcome");
            });
            assert!(
                matches!(
                    outcome_rx.recv_timeout(Duration::from_millis(50)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ),
                "cancel must wait for the writer lock"
            );
            assert!(
                !queued.is_cancelled(),
                "cancel must not trip the queued marker before taking the writer lock"
            );
            drop(writer);
            assert_eq!(
                outcome_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("the cancel completes after the writer lock is released"),
                CancelOutcome::NoOperation
            );
            handle.join().expect("cancel thread");
        });
        assert!(
            queued.is_cancelled(),
            "the cancel trips the queued marker under the writer lock"
        );
    }
}

#[cfg(test)]
mod grpc_tests {
    use super::*;

    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::Instant;

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{ConnectRequest, OperationResponse, Response};

    use crate::ipc::grpc::test_support::{TestServer, WAIT};

    fn connect_body(connection_id: u64) -> request::Body {
        request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id,
            auth: None,
        })
    }

    fn ok_operation(request_id: u64) -> TonicResponse<Response> {
        TonicResponse::new(Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Operation(OperationResponse {
                success: true,
                ..Default::default()
            })),
        })
    }

    fn assert_operation(body: response::Body) {
        match body {
            response::Body::Operation(operation) => assert!(operation.success),
            other => panic!("expected an operation response, got {other:?}"),
        }
    }

    /// Answer every request with a successful operation except request id 1,
    /// which blocks and records when its future is dropped.
    struct FirstRequestBlocks {
        started: mpsc::Sender<()>,
        dropped: Arc<AtomicBool>,
    }

    struct DropFlag(Arc<AtomicBool>);

    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[async_trait]
    impl SidecarService for FirstRequestBlocks {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            if request.request_id == 1 {
                let _flag = DropFlag(Arc::clone(&self.dropped));
                self.started.send(()).unwrap_or(());
                std::future::pending::<()>().await;
                unreachable!("the pending future never resolves")
            }
            Ok(ok_operation(request.request_id))
        }
    }

    #[test]
    fn grpc_request_deadline_cancels_the_rpc_and_keeps_the_session_alive() {
        let (started, started_rx) = mpsc::channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let server = TestServer::start(FirstRequestBlocks {
            started,
            dropped: Arc::clone(&dropped),
        });
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");

        let error = sidecar
            .request(1, connect_body(7), Some(Duration::from_millis(300)))
            .expect_err("the unanswered request must time out");
        assert!(matches!(error, IpcError::Timeout { .. }), "got {error:?}");
        started_rx
            .recv_timeout(WAIT)
            .expect("the handler did not start");
        assert!(
            !sidecar.session.is_dead(),
            "a per-request timeout must not kill the session"
        );

        let deadline = Instant::now() + WAIT;
        while !dropped.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dropped.load(Ordering::Acquire),
            "the timed-out RPC must be cancelled"
        );

        let body = sidecar
            .request(2, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
    }

    /// Answer every request with a successful operation.
    struct AlwaysOk;

    #[async_trait]
    impl SidecarService for AlwaysOk {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(ok_operation(request.request_id))
        }
    }

    #[test]
    fn grpc_abort_during_recv_does_not_end_the_session() {
        let server = TestServer::start(AlwaysOk);
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");

        // The reader is blocked in `recv` with no request in flight.
        sidecar.abort_request();
        assert!(
            !sidecar.session.is_dead(),
            "a per-request abort must not kill the session"
        );

        let body = sidecar
            .request(1, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
        assert!(!sidecar.session.is_dead());
    }

    /// Block the in-flight data request and never acknowledge a cancel.
    struct CancelNeverAcked {
        started: mpsc::Sender<()>,
    }

    #[async_trait]
    impl SidecarService for CancelNeverAcked {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            match &request.body {
                Some(request::Body::Cancel(_)) => std::future::pending::<()>().await,
                _ if request_id == 1 => {
                    self.started.send(()).unwrap_or(());
                    std::future::pending::<()>().await;
                }
                _ => return Ok(ok_operation(request_id)),
            }
            unreachable!("the pending future never resolves")
        }
    }

    #[test]
    fn grpc_cancel_ack_timeout_keeps_the_session_alive() {
        let (started, started_rx) = mpsc::channel();
        let server = TestServer::start(CancelNeverAcked { started });
        let sidecar = Sidecar::connect_grpc_plaintext(server.endpoint()).expect("connect");
        let mut capabilities = sidecar.capabilities();
        capabilities.supports_cancel = true;
        sidecar.install_capabilities(capabilities);

        let data_error = std::thread::scope(|scope| {
            let handle = scope
                .spawn(|| sidecar.request(1, connect_body(7), Some(Duration::from_millis(300))));
            started_rx
                .recv_timeout(WAIT)
                .expect("the data handler did not start");
            let outcome = sidecar.cancel(100, CancelTarget::Connection(7));
            assert_eq!(outcome, CancelOutcome::Transport);
            handle.join().expect("data request thread")
        });
        assert!(
            matches!(data_error, Err(IpcError::Timeout { .. })),
            "got {data_error:?}"
        );
        assert!(
            !sidecar.session.is_dead(),
            "a cancel acknowledgement timeout must not kill the session"
        );

        let body = sidecar
            .request(2, connect_body(7), Some(WAIT))
            .expect("the session stays usable");
        assert_operation(body);
    }

    #[test]
    fn grpc_connect_failure_is_a_sidecar_error() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let address = listener.local_addr().expect("reserved address");
        drop(listener);
        let endpoint = format!("http://{address}");

        let result = std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                drop(tx.send(Sidecar::connect_grpc_plaintext(&endpoint)));
            });
            rx.recv_timeout(WAIT)
                .expect("connect did not return within the bound")
        });

        assert!(
            matches!(result, Err(SidecarError::Connect(_))),
            "got {:?}",
            result.map(|_| "connected")
        );
    }

    #[test]
    fn an_oversize_host_request_is_refused_before_the_writer() {
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 9,
            body: Some(request::Body::Connect(flex_odbc_proto::ConnectRequest {
                connection_string: "x".repeat(crate::ipc::grpc::MAX_MESSAGE_SIZE + 1),
                connection_id: 0,
                auth: None,
            })),
        };
        let error = check_request_size(&request).expect_err("over the transport bound");
        assert!(
            matches!(error, IpcError::OversizeRequest { .. }),
            "got {error:?}"
        );
        assert!(error.is_request_failure());
        assert!(error.transport_applied_fate());

        let valid = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 10,
            body: Some(request::Body::Connect(flex_odbc_proto::ConnectRequest {
                connection_string: "valid".to_owned(),
                connection_id: 0,
                auth: None,
            })),
        };
        let expected = valid.encoded_len();
        assert_eq!(
            check_request_size(&valid).expect("within the transport bound"),
            expected
        );
    }

    #[test]
    fn the_transport_sources_create_no_odbc_sqlstates() {
        for (name, source) in [
            ("sidecar.rs", include_str!("sidecar.rs")),
            ("session.rs", include_str!("session.rs")),
            ("ipc/grpc.rs", include_str!("ipc/grpc.rs")),
        ] {
            let production = source
                .split_once("mod tests")
                .map_or(source, |(head, _)| head);
            for literal in [
                "\"HY008\"",
                "\"HYC00\"",
                "\"HY000\"",
                "\"28000\"",
                "\"08S01\"",
                "\"08001\"",
            ] {
                assert!(
                    !production.contains(literal),
                    "{name} must not create the ODBC SQLSTATE {literal}"
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "sidecar_test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "sidecar_seam_tests.rs"]
mod seam_tests;
