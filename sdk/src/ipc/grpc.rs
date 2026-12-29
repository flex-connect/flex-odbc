//! Blocking gRPC session transport over the unary `Sidecar.Call` RPC.
//!
//! The transport carries the same [`Request`] / [`Response`] envelope as the
//! pipe (ADR 0007 section 2): HTTP/2 frames the messages, so there is no 4-byte
//! length prefix and no opaque `bytes` wrapper. One operation is one unary
//! call, and a caller's `send` enqueues the request without waiting while
//! `recv` blocks on a `std::sync::mpsc` queue fed by the call tasks.
//!
//! One process-wide multi-thread tokio runtime drives every channel. A
//! transport close ends its dispatch task, which drops the channel; the
//! runtime itself is never shut down, so a later transport reuses it.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bytes::Bytes;
use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::metadata::AsciiMetadataValue;
use flex_odbc_proto::tonic::metadata::errors::InvalidMetadataValueBytes;
use flex_odbc_proto::tonic::transport::{
    Certificate, Channel, ClientTlsConfig, Endpoint, Identity,
};
use flex_odbc_proto::tonic::{Code, Status};
use flex_odbc_proto::{Request, Response};
#[cfg(test)]
use prost::Message;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use tokio::runtime::Runtime;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::error::{ConfigError, IpcError, ProtocolError, SidecarError, bound_diagnostic_message};
use crate::ipc::{
    PROTOCOL_VERSION, SessionAbort, SessionParts, SessionReceiver, SessionSender, SessionTransport,
};
use crate::sync::{CondvarExt, MutexExt};
use crate::transport::{GrpcClientPlan, LaunchPin};

/// The maximum encoded message size accepted in either direction: 64 MiB.
///
/// This is the same bound the pipe codec enforces. It is applied to the
/// generated client's and server's encode/decode limits and checked on
/// [`SessionSender::send`] before a request is queued or encoded.
pub const MAX_MESSAGE_SIZE: usize = 64 * 1024 * 1024;

/// Bound on one connection attempt, including a reconnect after the channel
/// drops.
///
/// The OS can take seconds to report a refused connection, so this keeps an
/// unreachable endpoint from blocking construction and a broken channel from
/// hanging a call. It is a transport-internal bound, not the session deadline.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);

/// How long a terminal close waits for the dispatch task to end after aborting
/// it.
///
/// The abort cancels the loop's `recv`, so it normally finishes at once; the
/// bound keeps `SQLFreeHandle(ENV)` from hanging on a task that cannot be
/// scheduled.
const DISPATCH_CLOSE_WAIT: Duration = Duration::from_secs(1);

/// The one Tokio runtime every transport in this process shares.
///
/// Four worker threads, named `flex-odbc-grpc`. The runtime is never shut
/// down: a transport close drops its channel and ends its dispatch task, so
/// `SQLFreeHandle(ENV)` still returns after the peer sees the close.
#[allow(clippy::expect_used)]
// The process-wide runtime is built once; a build failure is unrecoverable and
// has no caller to report to.
pub(crate) fn shared_runtime() -> &'static Runtime {
    static RUNTIME: std::sync::OnceLock<Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("flex-odbc-grpc")
            .build()
            .expect("the process-wide gRPC runtime builds")
    })
}

/// How many transports have started on the shared runtime (test-only).
#[cfg(test)]
static RUNTIME_USES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many transports have started on the shared runtime (test-only).
#[cfg(test)]
pub(crate) fn runtime_use_count() -> usize {
    RUNTIME_USES.load(Ordering::Relaxed)
}

/// How many endpoints the keepalive helper has configured (test-only).
#[cfg(test)]
static KEEPALIVE_ENDPOINTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Apply the transport keepalive settings to an endpoint.
///
/// HTTP/2 ping every 30 s with a 10 s timeout while idle, and a 60 s TCP
/// keepalive, so a half-open peer is detected instead of a call waiting
/// forever.
fn apply_keepalive(endpoint: Endpoint) -> Endpoint {
    #[cfg(test)]
    KEEPALIVE_ENDPOINTS.fetch_add(1, Ordering::Relaxed);
    endpoint
        .http2_keep_alive_interval(Duration::from_secs(30))
        .keep_alive_timeout(Duration::from_secs(10))
        .keep_alive_while_idle(true)
        .tcp_keepalive(Some(Duration::from_secs(60)))
}

/// How many endpoints the keepalive helper has configured (test-only).
#[cfg(test)]
pub(crate) fn keepalive_endpoint_count() -> usize {
    KEEPALIVE_ENDPOINTS.load(Ordering::Relaxed)
}

/// Request ids whose spawned call task panics on start (test-only).
#[cfg(test)]
static PANIC_REQUESTS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Panic the spawned call task for `request_id` (test-only).
///
/// The firewall must still remove the in-flight entry and send one
/// per-request error, so the caller does not wait out its deadline.
#[cfg(test)]
pub(crate) fn inject_call_panic(request_id: u64) {
    lock(&PANIC_REQUESTS).push(request_id);
}

/// Take an injected panic for `request_id`, if one is registered (test-only).
#[cfg(test)]
fn take_injected_panic(request_id: u64) -> bool {
    let mut pending = lock(&PANIC_REQUESTS);
    match pending.iter().position(|id| *id == request_id) {
        Some(index) => {
            pending.remove(index);
            true
        }
        None => false,
    }
}

/// A blocking [`SessionTransport`] over a gRPC channel.
pub struct GrpcTransport {
    state: Arc<TransportState>,
}

impl GrpcTransport {
    /// Connect eagerly to the plan's endpoint over TLS.
    ///
    /// A local material defect is [`SidecarError::Config`]; a failed channel or
    /// TLS handshake is [`SidecarError::Connect`] (ADR 0008 §5).
    pub fn connect(plan: &GrpcClientPlan) -> Result<Self, SidecarError> {
        let endpoint = tls_endpoint(plan)?;
        let token = token_metadata(plan)?;
        Self::start(&endpoint, token).map_err(SidecarError::Connect)
    }

    /// A plaintext in-process channel for the transport tests. Production
    /// constructors never accept plaintext.
    #[cfg(test)]
    pub(crate) fn connect_plaintext(endpoint: &str) -> Result<Self, IpcError> {
        let endpoint = apply_keepalive(
            Endpoint::from_shared(endpoint.to_owned())
                .map_err(|error| {
                    IpcError::Protocol(ProtocolError::new(format!(
                        "invalid gRPC endpoint: {error}"
                    )))
                })?
                .connect_timeout(CONNECT_TIMEOUT),
        );
        Self::start(&endpoint, None)
    }

    fn start(endpoint: &Endpoint, token: Option<AsciiMetadataValue>) -> Result<Self, IpcError> {
        // Pin the module before the first runtime thread can outlive an
        // unloaded DLL.
        if let Err(error) = crate::platform::pin_module(crate::platform::PinSite::Transport) {
            return Err(IpcError::Protocol(ProtocolError::new(format!(
                "could not pin the host module: {error}"
            ))));
        }
        #[cfg(test)]
        RUNTIME_USES.fetch_add(1, Ordering::Relaxed);
        let runtime = shared_runtime();

        let channel = runtime
            .block_on(endpoint.connect())
            .map_err(|_| IpcError::Closed)?;

        let client = SidecarClient::new(channel)
            .max_encoding_message_size(MAX_MESSAGE_SIZE)
            .max_decoding_message_size(MAX_MESSAGE_SIZE);

        let (request_tx, request_rx) = tokio_mpsc::unbounded_channel();
        let (results_tx, results_rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            dead: AtomicBool::new(false),
            abort_sent: AtomicBool::new(false),
            close_sent: AtomicBool::new(false),
            in_flight: Mutex::new(HashMap::new()),
            results_tx,
            token,
        });
        // The dispatch task owns the client and with it the channel. Its
        // handle lets a terminal close end that task, dropping the channel so
        // the peer observes the close; the shared runtime itself is never shut
        // down. The done guard signals the close wait once the client is gone.
        let dispatch_done = Arc::new(DispatchDone::new());
        let dispatch = runtime.spawn(dispatch_loop(DispatchTask {
            client,
            requests: request_rx,
            shared: Arc::clone(&shared),
            done: DispatchDoneGuard {
                done: Arc::clone(&dispatch_done),
            },
        }));

        Ok(Self {
            state: Arc::new(TransportState {
                request_tx,
                results_rx: Mutex::new(results_rx),
                shared,
                dispatch: Mutex::new(Some(dispatch)),
                dispatch_done,
            }),
        })
    }
}

/// Build the TLS endpoint from the resolved plan.
fn tls_endpoint(plan: &GrpcClientPlan) -> Result<Endpoint, SidecarError> {
    let host = if plan.uri_host.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{}]", plan.uri_host)
    } else {
        plan.uri_host.clone()
    };
    let endpoint = apply_keepalive(
        Endpoint::from_shared(format!("https://{host}:{}", plan.port))
            .map_err(|error| {
                SidecarError::Connect(IpcError::Protocol(ProtocolError::new(format!(
                    "invalid gRPC endpoint: {error}"
                ))))
            })?
            .connect_timeout(CONNECT_TIMEOUT),
    );
    if let Some(pin) = plan.pin.as_ref() {
        // A launch dial trusts exactly the child the host started: the pin
        // replaces the system store, with no fallback (ADR 0008 decision 12).
        let verifier: Arc<dyn ServerCertVerifier> =
            Arc::new(PinnedServerVerifier::new(pin.clone()));
        return endpoint
            .tls_config_with_verifier(ClientTlsConfig::new(), verifier)
            .map_err(|error| {
                SidecarError::Connect(IpcError::Protocol(ProtocolError::new(format!(
                    "invalid gRPC TLS configuration: {error}"
                ))))
            });
    }
    let tls = tls_config(plan)?;
    endpoint.tls_config(tls).map_err(|error| {
        SidecarError::Connect(IpcError::Protocol(ProtocolError::new(format!(
            "invalid gRPC TLS configuration: {error}"
        ))))
    })
}

/// A server-certificate verifier that accepts exactly the leaf whose SPKI
/// SHA-256 equals the minted pin. It consults no root store, presents no client
/// identity, and records a mismatch on the pin for the launcher.
struct PinnedServerVerifier {
    pin: LaunchPin,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinnedServerVerifier {
    // The ring provider's verification algorithms are the set the pinned leaf's
    // handshake signature must verify against; the provider factory is the only
    // way to reach them without installing a process-global default.
    #[allow(deprecated)]
    fn new(pin: LaunchPin) -> Self {
        Self {
            pin,
            algorithms: rustls::crypto::ring::default_provider().signature_verification_algorithms,
        }
    }
}

impl fmt::Debug for PinnedServerVerifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PinnedServerVerifier")
    }
}

impl ServerCertVerifier for PinnedServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        if self.pin.accepts_leaf(end_entity) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(RustlsError::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The injected test roots, when the seam is compiled in.
#[cfg(any(test, feature = "test-trust-roots"))]
fn injected_roots() -> Option<Vec<u8>> {
    crate::ipc::trust_roots::current()
}

/// The injected test roots; the seam is absent from a production build.
#[cfg(not(any(test, feature = "test-trust-roots")))]
fn injected_roots() -> Option<Vec<u8>> {
    None
}

/// Build the client TLS configuration. TLS is mandatory; there is no plaintext
/// production path.
///
/// The Windows system store is the only production trust source (ADR 0008
/// decision 2). The test-only seam, when a bundle is injected, replaces just
/// that root set.
fn tls_config(plan: &GrpcClientPlan) -> Result<ClientTlsConfig, SidecarError> {
    let tls = match injected_roots() {
        Some(roots) => ClientTlsConfig::new().ca_certificate(Certificate::from_pem(roots)),
        // Load the store once here so an unusable store is a local
        // configuration error rather than a later connect failure.
        None => {
            let roots = rustls_native_certs::load_native_certs();
            if roots.certs.is_empty() {
                return Err(SidecarError::Config(ConfigError::SystemTrustRoots));
            }
            ClientTlsConfig::new().with_native_roots()
        }
    };
    let tls = match (&plan.cert_pem, &plan.key_pem) {
        (Some(cert), Some(key)) => tls.identity(Identity::from_pem(cert.expose(), key.expose())),
        _ => tls,
    };
    Ok(tls.domain_name(plan.server_name.clone()))
}

/// Wrap a zeroizing owner's bytes as the `authorization` metadata value.
///
/// `AsciiMetadataValue` has no `Zeroize`, but `HeaderValue` stores the
/// `Bytes` from `Bytes::from_owner` without copying, and every clone shares
/// it, so the owner's buffer is wiped when the last clone drops.
fn bearer_metadata<O>(owner: O) -> Result<AsciiMetadataValue, InvalidMetadataValueBytes>
where
    O: AsRef<[u8]> + Send + 'static,
{
    AsciiMetadataValue::try_from(Bytes::from_owner(owner))
}

/// The `authorization: Bearer <token>` metadata built once at connect.
fn token_metadata(plan: &GrpcClientPlan) -> Result<Option<AsciiMetadataValue>, SidecarError> {
    let Some(token) = &plan.token else {
        return Ok(None);
    };
    let mut value = Vec::with_capacity("Bearer ".len() + token.expose().len());
    value.extend_from_slice(b"Bearer ");
    value.extend_from_slice(token.expose().as_bytes());
    match bearer_metadata(Zeroizing::new(value)) {
        Ok(mut metadata) => {
            metadata.set_sensitive(true);
            Ok(Some(metadata))
        }
        Err(_) => Err(SidecarError::Config(ConfigError::InvalidTokenValue {
            property: plan
                .token_property
                .unwrap_or(crate::config::PROPERTY_TRANSPORT_TOKEN_FILE),
        })),
    }
}

impl SessionTransport for GrpcTransport {
    fn into_split(self: Box<Self>) -> SessionParts {
        let state = self.state;
        SessionParts {
            sender: Box::new(GrpcSender {
                state: Arc::clone(&state),
            }),
            receiver: Box::new(GrpcReceiver {
                state: Arc::clone(&state),
            }),
            abort: Box::new(GrpcAbort { state }),
        }
    }
}

/// State owned by the split halves and the abort action.
struct TransportState {
    request_tx: tokio_mpsc::UnboundedSender<(Request, Option<Instant>)>,
    results_rx: Mutex<Receiver<Result<Response, IpcError>>>,
    shared: Arc<Shared>,
    /// The dispatch task. The terminal close aborts it so the task drops the
    /// client and channel before `free_env` returns.
    dispatch: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Signaled by the dispatch task's drop guard once the client and channel
    /// have been dropped; the bounded close wait parks on it instead of polling.
    dispatch_done: Arc<DispatchDone>,
}

/// Completion signal shared between the dispatch task and `close()`.
struct DispatchDone {
    finished: Mutex<bool>,
    condvar: Condvar,
}

impl DispatchDone {
    fn new() -> Self {
        Self {
            finished: Mutex::new(false),
            condvar: Condvar::new(),
        }
    }

    /// Mark the dispatch task done and wake every waiter.
    fn signal(&self) {
        *self.finished.lock_recover() = true;
        self.condvar.notify_all();
    }

    /// Wait until the signal fires or `deadline` passes.
    fn wait_until(&self, deadline: Instant) {
        let mut finished = self.finished.lock_recover();
        while !*finished {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (guard, _) = self.condvar.wait_timeout_recover(finished, deadline - now);
            finished = guard;
        }
    }
}

/// Drop guard for the dispatch task: signals completion when the task ends.
///
/// It must not panic and must not touch any other lock. Field order in
/// [`DispatchTask`] guarantees the client and channel drop before it fires.
struct DispatchDoneGuard {
    done: Arc<DispatchDone>,
}

impl Drop for DispatchDoneGuard {
    fn drop(&mut self) {
        self.done.signal();
    }
}

/// State owned by the dispatch task for its whole lifetime.
///
/// Fields drop in declaration order, so `client` (and with it the channel) is
/// released before `done` signals completion.
struct DispatchTask {
    client: SidecarClient<Channel>,
    requests: tokio_mpsc::UnboundedReceiver<(Request, Option<Instant>)>,
    shared: Arc<Shared>,
    /// Signals completion on drop; never read directly.
    #[allow(dead_code)]
    done: DispatchDoneGuard,
}

/// State shared with the dispatch and per-call tasks.
///
/// A spawned task holds this `Arc`, never the owning [`TransportState`].
struct Shared {
    dead: AtomicBool,
    abort_sent: AtomicBool,
    close_sent: AtomicBool,
    in_flight: Mutex<HashMap<u64, CancellationToken>>,
    results_tx: Sender<Result<Response, IpcError>>,
    /// `authorization: Bearer <token>`, inserted on every unary call, including
    /// the out-of-band cancel.
    ///
    /// `AsciiMetadataValue` has no `Zeroize`, so the value is backed by a
    /// `Bytes` whose owner wipes the header bytes when the last clone drops
    /// (see [`token_metadata`]).
    token: Option<AsciiMetadataValue>,
}

impl Shared {
    /// Queue one result and mark the transport dead when it is unrecoverable.
    fn record(&self, result: Result<Response, IpcError>) {
        if let Err(error) = &result
            && is_fatal(error)
        {
            self.dead.store(true, Ordering::Release);
        }
        drop(self.results_tx.send(result));
    }
}

/// The send half of a gRPC transport.
struct GrpcSender {
    state: Arc<TransportState>,
}

impl SessionSender for GrpcSender {
    fn send(
        &mut self,
        request: Request,
        encoded_len: usize,
        deadline: Option<Instant>,
    ) -> Result<(), IpcError> {
        let shared = &self.state.shared;
        if shared.dead.load(Ordering::Acquire) {
            return Err(IpcError::Closed);
        }

        if encoded_len > MAX_MESSAGE_SIZE {
            return Err(IpcError::Protocol(ProtocolError::new(format!(
                "request of {encoded_len} bytes exceeds the {MAX_MESSAGE_SIZE}-byte gRPC message bound"
            ))));
        }

        // A new request starts a fresh abort epoch: repeated aborts without a
        // send stay idempotent, while a per-request abort leaves the transport
        // usable for the next operation (ADR 0007 section 3).
        shared.abort_sent.store(false, Ordering::Release);

        if self.state.request_tx.send((request, deadline)).is_err() {
            shared.dead.store(true, Ordering::Release);
            drop(shared.results_tx.send(Err(IpcError::Closed)));
            return Err(IpcError::Closed);
        }
        Ok(())
    }
}

/// The receive half of a gRPC transport.
struct GrpcReceiver {
    state: Arc<TransportState>,
}

impl SessionReceiver for GrpcReceiver {
    fn recv(&mut self) -> Result<Response, IpcError> {
        let shared = &self.state.shared;
        let results = lock(&self.state.results_rx);

        if shared.dead.load(Ordering::Acquire) {
            return match results.try_recv() {
                Ok(result) => result,
                Err(_) => Err(IpcError::Closed),
            };
        }

        match results.recv() {
            Ok(result) => {
                // A server-reported failure is per-request; only a closed
                // channel, malformed reply, or authentication rejection is fatal.
                if let Err(IpcError::Closed | IpcError::Protocol(_) | IpcError::Unauthenticated) =
                    &result
                {
                    shared.dead.store(true, Ordering::Release);
                }
                result
            }
            Err(_) => {
                shared.dead.store(true, Ordering::Release);
                Err(IpcError::Closed)
            }
        }
    }
}

/// The abort action: cancel every in-flight call and unblock `recv`.
struct GrpcAbort {
    state: Arc<TransportState>,
}

impl SessionAbort for GrpcAbort {
    fn abort(&self) {
        let shared = &self.state.shared;
        // Idempotent: exactly one sentinel is enqueued for the session, no
        // matter how many times the supervisor or a deadline calls abort.
        if shared.abort_sent.swap(true, Ordering::AcqRel) {
            return;
        }

        cancel_in_flight(shared);
        drop(shared.results_tx.send(Err(IpcError::Aborted)));
    }

    fn close(&self) {
        let shared = &self.state.shared;
        // The terminal close happens once: a second call finds the flag set
        // and queues no second sentinel.
        if shared.close_sent.swap(true, Ordering::AcqRel) {
            return;
        }

        // Fail fast from now on and wake the reader with a terminal error.
        // `abort_sent` keeps a later per-request abort from queueing again.
        shared.dead.store(true, Ordering::Release);
        shared.abort_sent.store(true, Ordering::Release);
        cancel_in_flight(shared);
        drop(shared.results_tx.send(Err(IpcError::Closed)));

        // End the dispatch task, which drops the client and channel, so the
        // peer observes the connection close before `SQLFreeHandle(ENV)`
        // returns. The shared runtime itself stays alive for other transports.
        let dispatch = lock(&self.state.dispatch).take();
        let Some(dispatch) = dispatch else {
            return;
        };
        dispatch.abort();
        // `abort` only requests cancellation. Wait, bounded, for the task's
        // drop guard to fire after it drops its channel; a task that cannot be
        // scheduled is detached rather than blocking the close forever.
        self.state
            .dispatch_done
            .wait_until(Instant::now() + DISPATCH_CLOSE_WAIT);
        if dispatch.is_finished() && tokio::runtime::Handle::try_current().is_err() {
            // Reap the finished task's result. A finished task has already
            // dropped its channel; never block a runtime worker on its own
            // runtime.
            drop(shared_runtime().block_on(dispatch));
        }
    }
}

/// Cancel every call still registered in flight.
fn cancel_in_flight(shared: &Shared) {
    let tokens: Vec<CancellationToken> = lock(&shared.in_flight).values().cloned().collect();
    for token in tokens {
        token.cancel();
    }
}

/// Receive requests and spawn exactly one unary call task per request.
async fn dispatch_loop(mut task: DispatchTask) {
    while let Some((request, deadline)) = task.requests.recv().await {
        tokio::spawn(run_call(
            task.client.clone(),
            request,
            deadline,
            Arc::clone(&task.shared),
        ));
    }
}

/// The whole-millisecond budget a bounded call reports to the server and in a
/// timeout diagnostic; `None` for an unbounded call.
///
/// The gRPC `grpc-timeout` value is up to eight ASCII digits and a unit. A
/// whole-millisecond value keeps sub-second deadlines precise; an
/// already-expired deadline still expires promptly instead of reading as "no
/// timeout".
fn timeout_budget_millis(deadline: Option<Instant>) -> Option<u64> {
    let remaining = deadline?.saturating_duration_since(Instant::now());
    Some(u64::try_from(remaining.as_millis().clamp(1, 99_999_999)).unwrap_or(99_999_999))
}

/// Attach a precomputed `grpc-timeout` budget to an outgoing call.
fn apply_grpc_timeout(
    mut request: flex_odbc_proto::tonic::Request<Request>,
    budget_millis: Option<u64>,
) -> flex_odbc_proto::tonic::Request<Request> {
    if let Some(millis) = budget_millis {
        let value = format!("{millis}m");
        if let Ok(value) = value.parse() {
            request.metadata_mut().insert("grpc-timeout", value);
        }
    }
    request
}

/// Attach the operation's absolute deadline to an outgoing call as the gRPC
/// request timeout, so the server observes the same bound the host enforces.
///
/// `None` sends no timeout. A deadline already in the past is clamped to one
/// millisecond rather than underflowing.
#[cfg(test)]
pub(crate) fn with_deadline(
    request: flex_odbc_proto::tonic::Request<Request>,
    deadline: Option<Instant>,
) -> flex_odbc_proto::tonic::Request<Request> {
    apply_grpc_timeout(request, timeout_budget_millis(deadline))
}

/// Run one unary call, register its cancellation token, and queue the result.
///
/// The result is keyed by `request_id` that the task read from the request;
/// responses may reach `recv` in any order and the session routes by id.
/// Remove a call's in-flight entry on every exit path, and turn a panic in the
/// spawned task into one per-request error so the caller returns promptly.
struct CallGuard {
    shared: Arc<Shared>,
    request_id: u64,
}

impl Drop for CallGuard {
    fn drop(&mut self) {
        lock(&self.shared.in_flight).remove(&self.request_id);
        if std::thread::panicking() {
            self.shared.record(Err(IpcError::Server {
                request_id: self.request_id,
                code: "Internal".to_owned(),
                message: "the sidecar call task panicked".to_owned(),
            }));
        }
    }
}

async fn run_call(
    mut client: SidecarClient<Channel>,
    request: Request,
    deadline: Option<Instant>,
    shared: Arc<Shared>,
) {
    let request_id = request.request_id;
    let token = CancellationToken::new();
    lock(&shared.in_flight).insert(request_id, token.clone());
    let _guard = CallGuard {
        shared: Arc::clone(&shared),
        request_id,
    };

    #[cfg(test)]
    if take_injected_panic(request_id) {
        panic!("injected call panic for request {request_id}");
    }

    // Abort may have run between `send` and this registration; its one sentinel
    // is already queued and this call must not queue a second one.
    if shared.abort_sent.load(Ordering::Acquire) {
        token.cancel();
    }

    let mut tonic_request = flex_odbc_proto::tonic::Request::new(request);
    if let Some(value) = shared.token.clone() {
        tonic_request.metadata_mut().insert("authorization", value);
    }
    let timeout_budget = timeout_budget_millis(deadline);
    let tonic_request = apply_grpc_timeout(tonic_request, timeout_budget);

    let outcome = tokio::select! {
        biased;
        _ = token.cancelled() => None,
        result = client.call(tonic_request) => Some(result),
    };

    lock(&shared.in_flight).remove(&request_id);

    match outcome {
        // Abort already queued the sentinel; the cancellation branch queues none.
        None => {}
        Some(Ok(response)) => {
            let response = response.into_inner();
            if response.protocol_version != PROTOCOL_VERSION {
                shared.record(Err(IpcError::Protocol(ProtocolError::new(format!(
                    "response for request {request_id} carried protocol version {}, expected {PROTOCOL_VERSION}",
                    response.protocol_version
                )))));
            } else if response.request_id != request_id {
                // The wire contract echoes the request id; a mismatched unary
                // reply is malformed, not a per-request timeout (ADR 0007 §3).
                shared.record(Err(IpcError::Protocol(ProtocolError::new(format!(
                    "sidecar echoed request id {} (expected {request_id})",
                    response.request_id
                )))));
            } else {
                shared.record(Ok(response));
            }
        }
        Some(Err(status)) => shared.record(Err(map_status(
            &status,
            request_id,
            timeout_budget.unwrap_or(0),
        ))),
    }
}

/// The cross-SDK containment message a server answers when a handler panics.
const HANDLER_PANIC_MESSAGE: &str = "sidecar handler panicked";

/// The status message tonic's server `GrpcTimeout` layer reports when the
/// incoming `grpc-timeout` metadata elapses; tonic 0.14 answers `Cancelled`.
const GRPC_TIMEOUT_MESSAGE: &str = "Timeout expired";

/// The prost/tonic error reported when a reply exceeds the configured message
/// bound on either side of the wire. One oversized reply is a per-request
/// failure: the channel never carried a well-formed envelope, but the session
/// stays usable.
const MESSAGE_LIMIT_MESSAGE: &str = "message length too large";

/// Map a gRPC status onto the host's transport errors.
///
/// `Cancelled` is a per-request abort and `Unavailable` means the channel is
/// gone. `DeadlineExceeded` and tonic's server-side timeout cancellation are
/// per-request timeouts carrying the call's whole-millisecond budget (`0` for
/// an unbounded call) so the session stays usable. `FailedPrecondition`, an
/// `Internal` carrying the cross-SDK containment message, and a decode failure
/// for a reply over the message bound are per-request failures that leave the
/// channel usable; they name the request they failed so the session can route
/// them by id. Every other status is a protocol error carrying the code and
/// message.
fn map_status(status: &Status, request_id: u64, deadline_ms: u64) -> IpcError {
    match status.code() {
        Code::Cancelled if status.message() == GRPC_TIMEOUT_MESSAGE => {
            IpcError::Timeout { deadline_ms }
        }
        Code::Cancelled => IpcError::Aborted,
        Code::Unavailable => IpcError::Closed,
        Code::DeadlineExceeded => IpcError::Timeout { deadline_ms },
        Code::Unauthenticated | Code::PermissionDenied => IpcError::Unauthenticated,
        Code::FailedPrecondition => server_failure(status, request_id),
        // A peer that refuses one reply for exceeding a size bound has not
        // damaged the channel; the calling operation reports the failure.
        Code::ResourceExhausted => server_failure(status, request_id),
        _ if status.message().contains(MESSAGE_LIMIT_MESSAGE) => server_failure(status, request_id),
        Code::Internal if status.message() == HANDLER_PANIC_MESSAGE => {
            server_failure(status, request_id)
        }
        code => IpcError::Protocol(ProtocolError::new(format!(
            "gRPC {:?}: {}",
            code,
            bound_diagnostic_message(status.message())
        ))),
    }
}

/// Wrap a status the peer reported for one request.
///
/// The peer controls the message text, so it is bounded and stripped of control
/// characters before it reaches a diagnostic.
fn server_failure(status: &Status, request_id: u64) -> IpcError {
    IpcError::Server {
        request_id,
        code: format!("{:?}", status.code()),
        message: bound_diagnostic_message(status.message()),
    }
}

/// A `Closed`, `Protocol`, or authentication result is unrecoverable for the
/// transport.
fn is_fatal(error: &IpcError) -> bool {
    matches!(
        error,
        IpcError::Closed | IpcError::Protocol(_) | IpcError::Unauthenticated
    )
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_recover()
}

/// An in-process loopback tonic server shared by the transport, sidecar, and
/// environment tests.
#[cfg(test)]
pub(crate) mod test_support {
    use std::io;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::task::{Context, Poll};
    use std::time::Duration;

    use flex_odbc_proto::grpc::sidecar_server::{Sidecar, SidecarServer};
    use flex_odbc_proto::tonic::transport::server::Connected;
    use flex_odbc_proto::tonic::transport::{Certificate, Identity, Server, ServerTlsConfig};
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::TcpListener as TokioTcpListener;
    use tokio::net::TcpStream;
    use tokio_stream::StreamExt;
    use tokio_stream::wrappers::TcpListenerStream;

    use crate::test_certs::TlsIdentity;

    use super::MAX_MESSAGE_SIZE;

    /// Bound on every test wait, so a regression fails instead of hanging.
    pub(crate) const WAIT: Duration = Duration::from_secs(2);

    /// A tonic server on its own runtime, listening on loopback.
    pub(crate) struct TestServer {
        endpoint: String,
        live: Arc<AtomicUsize>,
        shutdown: Option<tokio::sync::oneshot::Sender<()>>,
        runtime: Option<tokio::runtime::Runtime>,
    }

    impl TestServer {
        /// Start a plaintext server. Only tests use this; the production
        /// constructor is TLS-only.
        pub(crate) fn start<S: Sidecar>(service: S) -> Self {
            Self::start_inner(service, None, false)
        }

        /// Start a TLS server. When `require_client_cert` is set, the listener
        /// demands a client certificate signed by the identity's CA.
        pub(crate) fn start_tls<S: Sidecar>(
            service: S,
            identity: &TlsIdentity,
            require_client_cert: bool,
        ) -> Self {
            let mut tls = ServerTlsConfig::new().identity(Identity::from_pem(
                identity.server_cert.as_bytes(),
                identity.server_key.as_bytes(),
            ));
            if require_client_cert {
                tls = tls
                    .client_ca_root(Certificate::from_pem(identity.ca_cert.as_bytes()))
                    .client_auth_optional(false);
            }
            Self::start_inner(service, Some(tls), true)
        }

        fn start_inner<S: Sidecar>(service: S, tls: Option<ServerTlsConfig>, secure: bool) -> Self {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("server runtime");
            let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
            let (address_tx, address_rx) = mpsc::channel();
            let live = Arc::new(AtomicUsize::new(0));
            let live_for_listener = Arc::clone(&live);

            runtime.spawn(async move {
                let listener = TokioTcpListener::bind("127.0.0.1:0")
                    .await
                    .expect("bind loopback listener");
                let address = listener.local_addr().expect("listener address");
                let scheme = if secure { "https" } else { "http" };
                address_tx
                    .send(format!("{scheme}://{address}"))
                    .expect("report listener address");

                let service = SidecarServer::new(service)
                    .max_decoding_message_size(MAX_MESSAGE_SIZE)
                    .max_encoding_message_size(MAX_MESSAGE_SIZE);
                let incoming = TcpListenerStream::new(listener).map(move |item| {
                    item.map(|inner| {
                        live_for_listener.fetch_add(1, Ordering::SeqCst);
                        CountingStream {
                            inner,
                            live: Arc::clone(&live_for_listener),
                        }
                    })
                });
                let mut builder = Server::builder();
                if let Some(tls) = tls {
                    builder = builder.tls_config(tls).expect("server TLS config");
                }
                builder
                    .add_service(service)
                    .serve_with_incoming_shutdown(incoming, async {
                        shutdown_rx.await.unwrap_or(());
                    })
                    .await
                    .expect("serve gRPC");
            });

            let endpoint = address_rx
                .recv_timeout(WAIT)
                .expect("server did not report an address");
            Self {
                endpoint,
                live,
                shutdown: Some(shutdown_tx),
                runtime: Some(runtime),
            }
        }

        pub(crate) fn endpoint(&self) -> &str {
            &self.endpoint
        }

        /// Accepted connections that are still open.
        pub(crate) fn live_connections(&self) -> usize {
            self.live.load(Ordering::SeqCst)
        }

        /// Stop the listener and forcibly close its remaining connections.
        ///
        /// Takes `&mut self` so a test can inspect [`Self::live_connections`]
        /// after the server is gone; [`Drop`] still performs the same stop.
        pub(crate) fn shutdown(&mut self) {
            self.stop();
        }

        fn stop(&mut self) {
            if let Some(shutdown) = self.shutdown.take() {
                shutdown.send(()).unwrap_or(());
            }
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown_timeout(WAIT);
            }
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop();
        }
    }

    /// A `TcpStream` that decrements the listener's live count when the server
    /// drops it.
    struct CountingStream {
        inner: TcpStream,
        live: Arc<AtomicUsize>,
    }

    impl Drop for CountingStream {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl AsyncRead for CountingStream {
        fn poll_read(
            self: Pin<&mut Self>,
            context: &mut Context<'_>,
            buffer: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Pin::new(&mut self.get_mut().inner).poll_read(context, buffer)
        }
    }

    impl AsyncWrite for CountingStream {
        fn poll_write(
            self: Pin<&mut Self>,
            context: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            Pin::new(&mut self.get_mut().inner).poll_write(context, bytes)
        }

        fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.get_mut().inner).poll_flush(context)
        }

        fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.get_mut().inner).poll_shutdown(context)
        }
    }

    impl Connected for CountingStream {
        type ConnectInfo = ();

        fn connect_info(&self) -> Self::ConnectInfo {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse};
    use flex_odbc_proto::{
        CancelResponse, ConnectRequest, HelloRequest, HelloResponse, OperationResponse, request,
        response,
    };

    use super::test_support::{TestServer, WAIT};
    use crate::config::{DriverConfig, GrpcAuthKeys};
    use crate::error::SidecarError;
    use crate::sidecar::{CancelOutcome, CancelTarget, Sidecar as Session, SidecarCapabilities};
    use crate::test_certs::TlsIdentity;
    use crate::transport::GrpcClientPlan;

    /// Echo the request id with protocol version 1.
    struct Echo;

    #[async_trait]
    impl Sidecar for Echo {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    /// Echo the request id with a successful operation reply.
    struct EchoOperation;

    #[async_trait]
    impl Sidecar for EchoOperation {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    ..OperationResponse::default()
                })),
            }))
        }
    }

    /// Reply with an unsupported protocol version.
    struct WrongVersion;

    #[async_trait]
    impl Sidecar for WrongVersion {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION + 1,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    /// Signal when the handler starts, block forever, and record when the
    /// future is dropped.
    struct BlockingHandler {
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
    impl Sidecar for BlockingHandler {
        async fn call(
            &self,
            _request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let _flag = DropFlag(Arc::clone(&self.dropped));
            self.started.send(()).unwrap_or(());
            std::future::pending::<()>().await;
            unreachable!("the pending future never resolves")
        }
    }

    /// Count calls without replying usefully.
    struct CountingHandler {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl Sidecar for CountingHandler {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let request = request.into_inner();
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: None,
            }))
        }
    }

    fn request(request_id: u64) -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: None,
        }
    }

    /// Run `recv` on a scoped thread and bound the wait.
    fn recv_bounded(
        receiver: &mut dyn SessionReceiver,
        wait: Duration,
    ) -> Result<Response, IpcError> {
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                drop(tx.send(receiver.recv()));
            });
            rx.recv_timeout(wait)
                .expect("recv did not return within the bound")
        })
    }

    fn connect(
        endpoint: &str,
    ) -> (
        Box<dyn SessionSender>,
        Box<dyn SessionReceiver>,
        Box<dyn SessionAbort>,
    ) {
        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect_plaintext(endpoint).expect("transport should connect"));
        let SessionParts {
            sender,
            receiver,
            abort,
        } = transport.into_split();
        (sender, receiver, abort)
    }

    #[test]
    fn request_round_trips_through_the_unary_call() {
        let server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender
            .send(request(7), request(7).encoded_len(), None)
            .expect("send");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("recv");

        assert_eq!(response.request_id, 7);
        assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    }

    #[test]
    fn responses_route_by_request_id() {
        let server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender
            .send(request(11), request(11).encoded_len(), None)
            .expect("send first");
        sender
            .send(request(22), request(22).encoded_len(), None)
            .expect("send second");

        let mut ids = vec![
            recv_bounded(receiver.as_mut(), WAIT)
                .expect("recv first")
                .request_id,
            recv_bounded(receiver.as_mut(), WAIT)
                .expect("recv second")
                .request_id,
        ];
        ids.sort_unstable();
        assert_eq!(ids, vec![11, 22]);
    }

    #[test]
    fn abort_cancels_the_in_flight_call_and_unblocks_recv() {
        let (started_tx, started_rx) = mpsc::channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let server = TestServer::start(BlockingHandler {
            started: started_tx,
            dropped: Arc::clone(&dropped),
        });
        let (mut sender, mut receiver, abort) = connect(server.endpoint());

        sender
            .send(request(5), request(5).encoded_len(), None)
            .expect("send");
        started_rx
            .recv_timeout(WAIT)
            .expect("handler did not start");

        let abort_thread = std::thread::spawn(move || abort.abort());
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should abort");
        assert!(matches!(error, IpcError::Aborted), "got {error:?}");
        abort_thread.join().expect("abort thread");

        let deadline = Instant::now() + WAIT;
        while !dropped.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dropped.load(Ordering::Acquire),
            "the handler future should be dropped when the RPC is cancelled"
        );
    }

    #[test]
    fn abort_unblocks_recv_with_no_call_in_flight() {
        let server = TestServer::start(Echo);
        let (_sender, mut receiver, abort) = connect(server.endpoint());

        abort.abort();
        abort.abort();

        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should abort");
        assert!(matches!(error, IpcError::Aborted), "got {error:?}");
    }

    #[test]
    fn oversize_request_is_rejected_before_send() {
        let calls = Arc::new(AtomicUsize::new(0));
        let server = TestServer::start(CountingHandler {
            calls: Arc::clone(&calls),
        });
        let (mut sender, _receiver, _abort) = connect(server.endpoint());

        let oversize = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 9,
            body: Some(request::Body::Connect(ConnectRequest {
                connection_string: "x".repeat(MAX_MESSAGE_SIZE + 1),
                connection_id: 0,
                auth: None,
            })),
        };
        let encoded_len = oversize.encoded_len();
        assert!(encoded_len > MAX_MESSAGE_SIZE);

        let error = sender
            .send(oversize, encoded_len, None)
            .expect_err("oversize send should fail");
        assert!(matches!(error, IpcError::Protocol(_)), "got {error:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the handler must not run");
    }

    #[test]
    fn transport_checks_the_caller_measured_length() {
        let calls = Arc::new(AtomicUsize::new(0));
        let server = TestServer::start(CountingHandler {
            calls: Arc::clone(&calls),
        });
        let (mut sender, _receiver, _abort) = connect(server.endpoint());

        let small = request(12);
        assert!(small.encoded_len() <= MAX_MESSAGE_SIZE);

        let error = sender
            .send(small, MAX_MESSAGE_SIZE + 1, None)
            .expect_err("the passed length is over the bound");
        assert!(matches!(error, IpcError::Protocol(_)), "got {error:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the handler must not run");
    }

    #[test]
    fn wrong_protocol_version_is_a_protocol_error() {
        let server = TestServer::start(WrongVersion);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender
            .send(request(3), request(3).encoded_len(), None)
            .expect("send");
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("recv should fail");
        assert!(matches!(error, IpcError::Protocol(_)), "got {error:?}");

        // A protocol error is unrecoverable: a later send fails fast.
        let error = sender
            .send(request(4), request(4).encoded_len(), None)
            .expect_err("send should fail fast");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
    }

    #[test]
    fn closed_endpoint_fails_fast() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a port");
        let address = listener.local_addr().expect("reserved address");
        drop(listener);
        let endpoint = format!("http://{address}");

        let result = std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                drop(tx.send(GrpcTransport::connect_plaintext(&endpoint)));
            });
            rx.recv_timeout(WAIT)
                .expect("connect did not return within the bound")
        });

        assert!(
            matches!(result, Err(IpcError::Closed)),
            "got {:?}",
            result.map(|_| "connected")
        );
    }

    #[test]
    fn dropped_channel_fails_fast() {
        let mut server = TestServer::start(Echo);
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        sender
            .send(request(1), request(1).encoded_len(), None)
            .expect("send before shutdown");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("recv before shutdown");
        assert_eq!(response.request_id, 1);

        server.shutdown();
        wait_for_live(&server, 0);

        // The server has dropped every connection, but the client channel may
        // not have processed that close yet. A call issued in that window is
        // cancelled by the channel teardown, which maps to `Aborted`, the
        // per-request abort sentinel (ADR 0007 section 3). Retrying is
        // synchronization with the channel close, not a relaxed expectation:
        // the loop ends only when the client observes `Closed`, and the final
        // asserted outcome is that `Closed`.
        let started = Instant::now();
        let error = loop {
            sender
                .send(request(2), request(2).encoded_len(), None)
                .expect("enqueue after shutdown");
            match recv_bounded(receiver.as_mut(), WAIT).expect_err("recv after shutdown") {
                IpcError::Closed => break IpcError::Closed,
                IpcError::Aborted if started.elapsed() < WAIT => {}
                other => panic!("got {other:?}"),
            }
        };
        assert!(matches!(error, IpcError::Closed), "got {error:?}");

        let started = Instant::now();
        let error = sender
            .send(request(3), request(3).encoded_len(), None)
            .expect_err("later send should fail");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
        assert!(
            started.elapsed() < WAIT,
            "a later send must return without blocking"
        );
    }

    fn write(dir: &Path, name: &str, contents: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, contents).expect("write test material");
        path
    }

    fn hello_body() -> request::Body {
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
            supports_bulk_operations: true,
            supports_enumeration: true,
            supports_type_info: true,
            supports_certificate_auth: true,
            supports_get_info_advertisement: true,
            supports_parameter_arrays: true,
            supports_transactions: true,
            supports_browse_connect: true,
        })
    }

    fn connect_body(connection_id: u64) -> request::Body {
        request::Body::Connect(ConnectRequest {
            connection_string: String::new(),
            connection_id,
            auth: None,
        })
    }

    fn hello_reply(request_id: u64) -> TonicResponse<Response> {
        TonicResponse::new(Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Hello(HelloResponse {
                version: PROTOCOL_VERSION,
                implementation: "test".to_owned(),
                supports_cancel: true,
                supports_auth_material: false,
                supports_auth_config: false,
                supports_static_cursor: false,
                supports_auth_refresh: false,
                supports_output_parameters: false,
                supports_integrated_auth: false,
                supports_bookmarks: false,
                supports_set_pos: false,
                supports_bulk_operations: false,
                supports_enumeration: false,
                supports_certificate_auth: false,
                supports_wide_decimal: false,
                supports_raw_sql: false,
                supports_type_info: false,
                supports_txn_capable: false,
                supports_get_info_advertisement: false,
                supports_parameter_arrays: false,
                supports_transactions: false,
                supports_user_name: false,
                supports_browse_connect: false,
                get_info_values: Vec::new(),
                unimplemented_functions: Vec::new(),
            })),
        })
    }

    fn cancel_reply(request_id: u64, target_request_id: u64) -> TonicResponse<Response> {
        TonicResponse::new(Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id,
                accepted: true,
                success: true,
                sql_state: String::new(),
                error_message: String::new(),
                diagnostics: Vec::new(),
            })),
        })
    }

    fn plan_for(endpoint: &str, dir: &Path, auth: GrpcAuthKeys) -> GrpcClientPlan {
        DriverConfig::test_grpc(endpoint, auth)
            .grpc_client_plan(dir)
            .unwrap_or_else(|error| panic!("plan: {error}"))
    }

    fn wait_for_live(server: &TestServer, expected: usize) {
        let deadline = Instant::now() + WAIT;
        while server.live_connections() != expected && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            server.live_connections(),
            expected,
            "the server should have {expected} live connection(s)"
        );
    }

    /// Record the `authorization` metadata of every call and answer `hello`;
    /// a data call blocks until the sidecar is shut down.
    struct RecordingAuth {
        seen: Arc<Mutex<Vec<String>>>,
        started: mpsc::Sender<()>,
    }

    #[async_trait]
    impl Sidecar for RecordingAuth {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let value = request
                .metadata()
                .get("authorization")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            self.seen.lock_recover().push(value);

            let request = request.into_inner();
            match &request.body {
                Some(request::Body::Hello(_)) => Ok(hello_reply(request.request_id)),
                Some(request::Body::Cancel(cancel)) => {
                    Ok(cancel_reply(request.request_id, cancel.target_request_id))
                }
                _ => {
                    self.started.send(()).unwrap_or(());
                    std::future::pending::<()>().await;
                    unreachable!("the pending future never resolves")
                }
            }
        }
    }

    #[test]
    fn token_metadata_carries_the_bearer_header() {
        let dir = tempfile::tempdir().expect("tempdir");
        let token = write(dir.path(), "token", b"test-token\n");
        let auth = GrpcAuthKeys {
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for("https://localhost:443", dir.path(), auth);

        let metadata = token_metadata(&plan)
            .expect("the token is a valid header value")
            .expect("a token file yields metadata");
        assert_eq!(
            metadata.to_str().expect("the header is ASCII"),
            "Bearer test-token"
        );
    }

    #[test]
    fn bearer_metadata_is_marked_sensitive() {
        let dir = tempfile::tempdir().expect("tempdir");
        let token = write(dir.path(), "token", b"test-token\n");
        let auth = GrpcAuthKeys {
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for("https://localhost:443", dir.path(), auth);

        let metadata = token_metadata(&plan)
            .expect("the token is a valid header value")
            .expect("a token file yields metadata");
        assert!(metadata.is_sensitive());
    }

    #[test]
    fn bearer_metadata_wipes_its_buffer_when_the_last_clone_drops() {
        use zeroize::Zeroize;

        struct WipeOnDrop {
            bytes: Vec<u8>,
            dropped: Arc<AtomicBool>,
        }

        impl AsRef<[u8]> for WipeOnDrop {
            fn as_ref(&self) -> &[u8] {
                &self.bytes
            }
        }

        impl Drop for WipeOnDrop {
            fn drop(&mut self) {
                self.bytes.zeroize();
                self.dropped.store(true, Ordering::Release);
            }
        }

        let dropped = Arc::new(AtomicBool::new(false));
        let metadata = bearer_metadata(WipeOnDrop {
            bytes: b"Bearer test-token".to_vec(),
            dropped: Arc::clone(&dropped),
        })
        .expect("the bearer header is valid ASCII");
        let clone = metadata.clone();
        drop(metadata);
        assert!(
            !dropped.load(Ordering::Acquire),
            "a live clone keeps the buffer"
        );
        drop(clone);
        assert!(
            dropped.load(Ordering::Acquire),
            "the last clone wipes the buffer"
        );
    }

    #[test]
    fn token_is_sent_on_every_call_including_cancel() {
        let identity = TlsIdentity::generate();
        let (started_tx, started_rx) = mpsc::channel();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let server = TestServer::start_tls(
            RecordingAuth {
                seen: Arc::clone(&seen),
                started: started_tx,
            },
            &identity,
            false,
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let _roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        let token = write(dir.path(), "token", b"test-token\n");
        let auth = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(server.endpoint(), dir.path(), auth);
        let session = Session::connect_grpc(&plan).expect("connect");
        session.install_capabilities(SidecarCapabilities {
            supports_cancel: true,
            ..Default::default()
        });

        session.request(0, hello_body(), Some(WAIT)).expect("hello");
        let data_error = std::thread::scope(|scope| {
            let handle = scope.spawn(|| session.request(1, connect_body(7), Some(WAIT)));
            started_rx
                .recv_timeout(WAIT)
                .expect("the data handler did not start");
            let outcome = session.cancel(100, CancelTarget::Connection(7));
            assert_eq!(outcome, CancelOutcome::Accepted);

            let deadline = Instant::now() + WAIT;
            while seen.lock_recover().len() < 3 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            session.shutdown();
            handle.join().expect("data request thread")
        });
        assert!(
            data_error.is_err(),
            "the shutdown ends the blocked data request"
        );

        let seen = seen.lock_recover().clone();
        assert_eq!(seen.len(), 3, "hello, data, and cancel calls");
        for value in seen {
            assert_eq!(value, "Bearer test-token");
        }
    }

    #[test]
    fn tls_with_injected_roots_and_server_name_opens_a_channel() {
        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(Echo, &identity, false);

        let dir = tempfile::tempdir().expect("tempdir");
        let _roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        let token = write(dir.path(), "token", b"tls-token\n");
        let auth = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(server.endpoint(), dir.path(), auth);

        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect(&plan).expect("TLS connect"));
        let SessionParts {
            mut sender,
            mut receiver,
            abort: _abort,
        } = transport.into_split();
        sender
            .send(request(21), request(21).encoded_len(), None)
            .expect("send");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("recv");
        assert_eq!(response.request_id, 21);
    }

    #[test]
    fn untrusted_or_mismatched_server_certificate_is_an_establish_failure() {
        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(Echo, &identity, false);

        let dir = tempfile::tempdir().expect("tempdir");
        let token = write(dir.path(), "token", b"tls-token\n");
        let without_ca = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(server.endpoint(), dir.path(), without_ca);
        assert!(
            matches!(GrpcTransport::connect(&plan), Err(SidecarError::Connect(_))),
            "an untrusted certificate is an establish failure"
        );

        // A certificate that names only `localhost`, reached by IP without an
        // override, fails hostname verification.
        let mismatched = TlsIdentity::generate_with(&["localhost"]);
        let mismatched_server = TestServer::start_tls(Echo, &mismatched, false);
        let dir = tempfile::tempdir().expect("tempdir");
        let _roots =
            crate::ipc::trust_roots::TrustRootsGuard::install(mismatched.ca_cert.as_bytes())
                .expect("install the test trust roots");
        let token = write(dir.path(), "token", b"tls-token\n");
        let mismatched_extra = GrpcAuthKeys {
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(mismatched_server.endpoint(), dir.path(), mismatched_extra);
        assert!(
            matches!(GrpcTransport::connect(&plan), Err(SidecarError::Connect(_))),
            "a hostname mismatch is an establish failure"
        );
    }

    #[test]
    fn mutual_tls_presents_the_client_certificate() {
        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(Echo, &identity, true);

        let dir = tempfile::tempdir().expect("tempdir");
        let _roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        let client_cert = write(dir.path(), "client.pem", identity.client_cert.as_bytes());
        let client_key = write(dir.path(), "client.key", identity.client_key.as_bytes());
        let token = write(dir.path(), "token", b"tls-token\n");

        let with_cert = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            cert: Some(client_cert),
            key: Some(client_key),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(server.endpoint(), dir.path(), with_cert);
        GrpcTransport::connect(&plan).expect("mTLS connect");

        // A loopback token satisfies the credential rule, but the server still
        // requires the client certificate, so the handshake fails.
        let without_cert = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let plan = plan_for(server.endpoint(), dir.path(), without_cert);
        assert!(
            plan.cert_pem.is_none(),
            "the plan must not present a client certificate"
        );
        // TLS 1.3 lets the client finish its side of the handshake before the
        // server has validated a client certificate, so the rejection may
        // surface on the first call rather than in `connect`; either way the
        // transport never completes a call without the credential.
        match GrpcTransport::connect(&plan) {
            Err(SidecarError::Connect(_)) => {}
            Ok(transport) => {
                let mut parts = Box::new(transport).into_split();
                parts
                    .sender
                    .send(request(1), request(1).encoded_len(), None)
                    .expect("enqueue");
                let error = recv_bounded(parts.receiver.as_mut(), WAIT)
                    .expect_err("the call must fail without a client certificate");
                assert!(
                    matches!(
                        error,
                        IpcError::Protocol(_)
                            | IpcError::Closed
                            | IpcError::Unauthenticated
                            | IpcError::Aborted
                    ),
                    "got {error:?}"
                );
            }
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    /// Reject every call but `hello` with `Unauthenticated`.
    struct RejectAfterHello;

    #[async_trait]
    impl Sidecar for RejectAfterHello {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            match &request.body {
                Some(request::Body::Hello(_)) => Ok(hello_reply(request.request_id)),
                _ => Err(Status::unauthenticated("rejected")),
            }
        }
    }

    #[test]
    fn mid_session_authentication_rejection_is_fatal() {
        let server = TestServer::start(RejectAfterHello);
        let session = Session::connect_grpc_plaintext(server.endpoint()).expect("connect");
        session.request(0, hello_body(), Some(WAIT)).expect("hello");

        let error = session
            .request(1, connect_body(7), Some(WAIT))
            .expect_err("the rejected call fails");
        assert!(matches!(error, IpcError::Unauthenticated), "got {error:?}");
        assert!(session.session_is_dead(), "the session is dead");

        let started = Instant::now();
        let error = session
            .request(2, connect_body(7), Some(WAIT))
            .expect_err("a later call fails fast");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
        assert!(started.elapsed() < WAIT);
    }

    /// Block the first call past its incoming `grpc-timeout`, then echo.
    struct DeadlineOnce {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl Sidecar for DeadlineOnce {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                std::future::pending::<()>().await;
                unreachable!("the pending future never resolves")
            }
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 7,
                    ..OperationResponse::default()
                })),
            }))
        }
    }

    /// Answer the first data call with the pinned panic status, then echo.
    struct PanicOnce {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl Sidecar for PanicOnce {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            if let Some(request::Body::Hello(_)) = request.body {
                return Ok(hello_reply(request.request_id));
            }
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(Status::internal(HANDLER_PANIC_MESSAGE));
            }
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 7,
                    ..OperationResponse::default()
                })),
            }))
        }
    }

    #[test]
    fn a_server_expired_grpc_timeout_is_a_per_request_timeout() {
        let server = TestServer::start(DeadlineOnce {
            calls: AtomicUsize::new(0),
        });
        let (mut sender, mut receiver, _abort) = connect(server.endpoint());

        let deadline = Instant::now() + Duration::from_millis(100);
        let first = request(1);
        let first_len = first.encoded_len();
        sender.send(first, first_len, Some(deadline)).expect("send");
        let started = Instant::now();
        let error = recv_bounded(receiver.as_mut(), WAIT).expect_err("the expired call fails");
        assert!(
            started.elapsed() < WAIT,
            "the server answers the expired grpc-timeout within the test bound"
        );
        match error {
            IpcError::Timeout { deadline_ms } => assert!(
                (1..=100).contains(&deadline_ms),
                "the timeout reports the call's budget, got {deadline_ms}"
            ),
            other => panic!("expected a timeout, got {other:?}"),
        }

        let second = request(2);
        let second_len = second.encoded_len();
        sender
            .send(second, second_len, Some(Instant::now() + WAIT))
            .expect("send second");
        let response = recv_bounded(receiver.as_mut(), WAIT).expect("the next request succeeds");
        assert_eq!(response.request_id, 2);
    }

    #[test]
    fn server_failure_keeps_the_transport_alive() {
        let server = TestServer::start(PanicOnce {
            calls: AtomicUsize::new(0),
        });
        let session = Session::connect_grpc_plaintext(server.endpoint()).expect("connect");
        session.request(0, hello_body(), Some(WAIT)).expect("hello");

        let error = session
            .request(1, connect_body(7), Some(WAIT))
            .expect_err("the panicking call fails");
        match error {
            IpcError::Server {
                request_id,
                code,
                message,
            } => {
                assert_eq!(request_id, 1, "the failure names the call that failed");
                assert_eq!(code, "Internal");
                assert_eq!(message, HANDLER_PANIC_MESSAGE);
            }
            other => panic!("expected a server failure, got {other:?}"),
        }
        assert!(
            !session.session_is_dead(),
            "a per-request server failure leaves the transport alive"
        );

        session
            .request(2, connect_body(7), Some(WAIT))
            .expect("the next request round-trips");
        wait_for_live(&server, 1);
    }

    #[test]
    fn server_failure_bounds_and_sanitizes_the_message() {
        let message = format!("{}\u{1}", "z".repeat(10_000));
        let error = server_failure(&Status::internal(message), 9);
        match error {
            IpcError::Server {
                request_id,
                message,
                ..
            } => {
                assert_eq!(request_id, 9);
                assert!(
                    message.len() <= 4 * 1024,
                    "the server failure message is bounded to 4 KiB"
                );
                assert!(message.chars().all(|character| character == 'z'));
            }
            other => panic!("expected a server failure, got {other:?}"),
        }
    }

    #[test]
    fn channel_closes_on_shutdown() {
        let server = TestServer::start(Echo);
        let session = Session::connect_grpc_plaintext(server.endpoint()).expect("connect");
        wait_for_live(&server, 1);

        session.shutdown();
        wait_for_live(&server, 0);

        let error = session
            .request(3, connect_body(7), Some(WAIT))
            .expect_err("a request after shutdown fails fast");
        assert!(matches!(error, IpcError::Closed), "got {error:?}");
    }

    #[test]
    fn status_mapping_is_explicit() {
        const REQUEST_ID: u64 = 41;
        assert!(matches!(
            map_status(&Status::cancelled("cancelled"), REQUEST_ID, 0),
            IpcError::Aborted
        ));
        assert!(matches!(
            map_status(&Status::unavailable("unavailable"), REQUEST_ID, 0),
            IpcError::Closed
        ));
        assert!(matches!(
            map_status(&Status::unauthenticated("no token"), REQUEST_ID, 0),
            IpcError::Unauthenticated
        ));
        assert!(matches!(
            map_status(&Status::permission_denied("forbidden"), REQUEST_ID, 0),
            IpcError::Unauthenticated
        ));
        assert_eq!(
            map_status(&Status::unauthenticated("no token"), REQUEST_ID, 0).to_string(),
            "the sidecar rejected the client credentials"
        );

        match map_status(
            &Status::failed_precondition("the session is closed"),
            REQUEST_ID,
            0,
        ) {
            IpcError::Server {
                request_id,
                code,
                message,
            } => {
                assert_eq!(request_id, REQUEST_ID);
                assert_eq!(code, "FailedPrecondition");
                assert_eq!(message, "the session is closed");
            }
            other => panic!("expected a server failure, got {other:?}"),
        }
        assert!(
            map_status(&Status::failed_precondition("closed"), REQUEST_ID, 0).is_server_failure(),
            "a failed precondition is per-request"
        );
        assert!(
            map_status(&Status::internal(HANDLER_PANIC_MESSAGE), REQUEST_ID, 0).is_server_failure(),
            "the pinned panic containment status is per-request"
        );
        assert!(
            map_status(&Status::internal(HANDLER_PANIC_MESSAGE), REQUEST_ID, 0)
                .transport_applied_fate(),
            "a server failure must not tear the session down"
        );
        assert!(
            map_status(
                &Status::internal(
                    "Error, decoded message length too large: found 67108865 bytes, the limit is: 67108864 bytes"
                ),
                REQUEST_ID,
                0
            )
            .transport_applied_fate(),
            "one oversized reply is per-request and leaves the session usable"
        );

        // Any other `Internal` stays a fatal protocol error.
        match map_status(&Status::internal("some other message"), REQUEST_ID, 0) {
            IpcError::Protocol(message) => {
                assert!(message.message().contains("Internal"), "message: {message}");
                assert!(
                    message.message().contains("some other message"),
                    "message: {message}"
                );
            }
            other => panic!("expected a protocol error, got {other:?}"),
        }

        match map_status(&Status::invalid_argument("bad argument"), REQUEST_ID, 0) {
            IpcError::Protocol(message) => {
                assert!(
                    message.message().contains("InvalidArgument"),
                    "message: {message}"
                );
                assert!(
                    message.message().contains("bad argument"),
                    "message: {message}"
                );
            }
            other => panic!("expected a protocol error, got {other:?}"),
        }
    }

    #[test]
    fn deadline_exceeded_maps_to_a_per_request_timeout() {
        const REQUEST_ID: u64 = 42;
        const BUDGET_MS: u64 = 75;
        let error = map_status(
            &Status::deadline_exceeded("deadline exceeded"),
            REQUEST_ID,
            BUDGET_MS,
        );
        match &error {
            IpcError::Timeout { deadline_ms } => assert_eq!(*deadline_ms, BUDGET_MS),
            other => panic!("expected a timeout, got {other:?}"),
        }
        assert!(
            error.transport_applied_fate(),
            "a missed deadline keeps the session usable"
        );
        assert!(
            !is_fatal(&error),
            "a timeout must not mark the transport dead"
        );

        // tonic's server `GrpcTimeout` layer answers `Cancelled` with this
        // message when the incoming `grpc-timeout` elapses.
        match map_status(
            &Status::cancelled(GRPC_TIMEOUT_MESSAGE),
            REQUEST_ID,
            BUDGET_MS,
        ) {
            IpcError::Timeout { deadline_ms } => assert_eq!(deadline_ms, BUDGET_MS),
            other => panic!("expected a timeout, got {other:?}"),
        }
        assert!(
            matches!(
                map_status(&Status::cancelled("cancelled"), REQUEST_ID, BUDGET_MS),
                IpcError::Aborted
            ),
            "a plain cancellation stays a per-request abort"
        );
    }

    /// A launch dial builds a pinned TLS client config with no root store.
    #[test]
    fn launch_plan_builds_a_pinned_client_config() {
        let plan = DriverConfig::test_launch(
            std::path::PathBuf::from(r"C:\sidecar.exe"),
            GrpcAuthKeys::default(),
        )
        .grpc_client_plan(Path::new(""))
        .expect("launch plan");
        assert!(plan.pin.is_none(), "the base launch plan carries no pin");
        assert!(plan.cert_pem.is_none() && plan.key_pem.is_none());

        let dial = plan.for_launch_dial(
            4321,
            crate::secret::Secret::new("minted-token".to_owned()),
            crate::transport::LaunchPin::new([3_u8; 32]),
        );
        assert!(dial.pin.is_some(), "a launch dial carries the pin");
        assert!(
            tls_endpoint(&dial).is_ok(),
            "a launch dial builds a pinned TLS endpoint"
        );
    }

    /// The pinned verifier accepts the minted leaf, rejects another child's,
    /// and records the mismatch on the shared pin the launcher holds.
    #[test]
    fn pinned_verifier_accepts_the_minted_leaf_and_records_a_mismatch() {
        use rustls::pki_types::pem::PemObject;

        let first = crate::launcher::LaunchMaterial::mint().expect("first mint");
        let second = crate::launcher::LaunchMaterial::mint().expect("second mint");
        let pin = first.pin();
        let verifier = PinnedServerVerifier::new(pin.clone());

        let first_leaf = CertificateDer::from_pem_slice(first.cert_pem().expose())
            .expect("the minted certificate is PEM");
        let second_leaf = CertificateDer::from_pem_slice(second.cert_pem().expose())
            .expect("the second certificate is PEM");
        let name =
            ServerName::IpAddress(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST).into());

        verifier
            .verify_server_cert(&first_leaf, &[], &name, &[], UnixTime::now())
            .expect("the pin accepts the minted leaf");
        assert!(
            !pin.recorded_mismatch(),
            "a matching leaf records no mismatch"
        );

        verifier
            .verify_server_cert(&second_leaf, &[], &name, &[], UnixTime::now())
            .expect_err("the pin rejects another child's leaf");
        assert!(
            pin.recorded_mismatch(),
            "the verifier's clone shares the mismatch record"
        );
    }

    #[test]
    fn an_absolute_deadline_becomes_the_grpc_request_timeout() {
        let request = flex_odbc_proto::tonic::Request::new(Request::default());
        let bounded = with_deadline(request, Some(Instant::now() + Duration::from_millis(400)));
        let timeout = bounded
            .metadata()
            .get("grpc-timeout")
            .expect("a bounded call carries grpc-timeout")
            .to_str()
            .expect("an ASCII timeout value");
        assert!(
            timeout.ends_with('m'),
            "a sub-second deadline is sent in milliseconds, got {timeout}"
        );

        let unbounded = with_deadline(
            flex_odbc_proto::tonic::Request::new(Request::default()),
            None,
        );
        assert!(
            unbounded.metadata().get("grpc-timeout").is_none(),
            "an unbounded call sends no timeout"
        );
    }

    #[test]
    fn two_transports_share_one_process_runtime() {
        let server = TestServer::start(Echo);
        let before = runtime_use_count();
        let first = GrpcTransport::connect_plaintext(server.endpoint()).expect("first transport");
        let second = GrpcTransport::connect_plaintext(server.endpoint()).expect("second transport");
        assert!(
            std::ptr::eq(shared_runtime(), shared_runtime()),
            "the runtime is one process-wide OnceLock"
        );
        assert_eq!(
            runtime_use_count(),
            before + 2,
            "both transports start on the shared runtime"
        );
        drop((first, second));
    }

    #[test]
    fn a_transport_close_keeps_the_shared_runtime_alive() {
        let server = TestServer::start(Echo);
        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect_plaintext(server.endpoint()).expect("transport"));
        let parts = transport.into_split();
        parts.abort.close();
        assert_eq!(
            shared_runtime().block_on(async { 7 }),
            7,
            "the shared runtime is never shut down by a transport close"
        );
        let deadline = Instant::now() + WAIT;
        while server.live_connections() != 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            server.live_connections(),
            0,
            "the closed transport's channel ended"
        );
    }

    #[test]
    fn close_returns_promptly_once_the_dispatch_task_finishes() {
        let server = TestServer::start(Echo);
        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect_plaintext(server.endpoint()).expect("transport"));
        let parts = transport.into_split();
        let deadline = Instant::now() + WAIT;
        while server.live_connections() != 1 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(server.live_connections(), 1, "the channel is open");

        let started = Instant::now();
        parts.abort.close();
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(250),
            "close returns as soon as the dispatch task signals, elapsed {elapsed:?}"
        );
        assert!(
            elapsed < DISPATCH_CLOSE_WAIT,
            "close returns before the stuck-task bound, elapsed {elapsed:?}"
        );

        let deadline = Instant::now() + WAIT;
        while server.live_connections() != 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            server.live_connections(),
            0,
            "the peer observed the channel close"
        );

        let second = Instant::now();
        parts.abort.close();
        assert!(
            second.elapsed() < Duration::from_millis(250),
            "a second close returns promptly"
        );
    }

    #[test]
    fn close_is_bounded_and_detaches_a_stuck_dispatch_task() {
        let (request_tx, _request_rx) = tokio_mpsc::unbounded_channel();
        let (results_tx, results_rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            dead: AtomicBool::new(false),
            abort_sent: AtomicBool::new(false),
            close_sent: AtomicBool::new(false),
            in_flight: Mutex::new(HashMap::new()),
            results_tx,
            token: None,
        });
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let dropped = Arc::new(AtomicBool::new(false));
        let completed = Arc::new(AtomicBool::new(false));

        /// Release the stuck worker even if an assertion panics.
        struct ReleaseGuard(Option<Sender<()>>);

        impl Drop for ReleaseGuard {
            fn drop(&mut self) {
                if let Some(tx) = self.0.take() {
                    tx.send(()).unwrap_or(());
                }
            }
        }

        let mut release = ReleaseGuard(Some(release_tx));
        let dropped_for_task = Arc::clone(&dropped);
        let completed_for_task = Arc::clone(&completed);
        let dispatch = shared_runtime().spawn(async move {
            let _drop = DropFlag(dropped_for_task);
            started_tx.send(()).unwrap_or(());
            release_rx.recv_timeout(WAIT).unwrap_or(());
            completed_for_task.store(true, Ordering::Release);
        });
        started_rx
            .recv_timeout(WAIT)
            .expect("the stuck dispatch task started");

        let state = Arc::new(TransportState {
            request_tx,
            results_rx: Mutex::new(results_rx),
            shared,
            dispatch: Mutex::new(Some(dispatch)),
            dispatch_done: Arc::new(DispatchDone::new()),
        });

        let started = Instant::now();
        GrpcAbort { state }.close();
        let elapsed = started.elapsed();
        assert!(
            elapsed >= DISPATCH_CLOSE_WAIT - Duration::from_millis(100),
            "close waits out the full bound, elapsed {elapsed:?}"
        );
        assert!(
            elapsed <= DISPATCH_CLOSE_WAIT + Duration::from_millis(500),
            "close returns at the bound, elapsed {elapsed:?}"
        );
        assert!(
            !dropped.load(Ordering::Acquire),
            "the stuck task is detached, not joined"
        );

        if let Some(tx) = release.0.take() {
            tx.send(()).unwrap_or(());
        }
        let deadline = Instant::now() + WAIT;
        while !dropped.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            dropped.load(Ordering::Acquire),
            "the stuck task finished and dropped"
        );
        assert!(
            completed.load(Ordering::Acquire),
            "the stuck task ran to completion"
        );
    }

    #[test]
    fn close_inside_a_runtime_context_returns_without_blocking_on_the_handle() {
        let server = TestServer::start(Echo);
        let transport: Box<dyn SessionTransport> =
            Box::new(GrpcTransport::connect_plaintext(server.endpoint()).expect("transport"));
        let parts = transport.into_split();
        let deadline = Instant::now() + WAIT;
        while server.live_connections() != 1 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(server.live_connections(), 1, "the channel is open");

        let abort = parts.abort;
        let elapsed = shared_runtime().block_on(async move {
            let started = Instant::now();
            abort.close();
            started.elapsed()
        });
        assert!(
            elapsed < Duration::from_millis(250),
            "close inside a runtime context returns promptly without panicking, elapsed {elapsed:?}"
        );

        let deadline = Instant::now() + WAIT;
        while server.live_connections() != 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            server.live_connections(),
            0,
            "the peer observed the channel close"
        );
        assert_eq!(
            shared_runtime().block_on(async { 7 }),
            7,
            "the shared runtime remains usable after a close from inside it"
        );
    }

    #[test]
    fn both_endpoint_constructors_apply_keepalive() {
        let identity = TlsIdentity::generate();
        let server = TestServer::start(Echo);
        let dir = tempfile::tempdir().expect("tempdir");
        let _roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        let token = write(dir.path(), "token", b"keepalive-token\n");
        let auth = GrpcAuthKeys {
            server_name: Some("localhost".to_owned()),
            token_file: Some(token),
            ..GrpcAuthKeys::default()
        };
        let before = keepalive_endpoint_count();
        let plan = plan_for("https://127.0.0.1:1", dir.path(), auth);
        tls_endpoint(&plan).expect("the TLS endpoint builds");
        let _transport =
            GrpcTransport::connect_plaintext(server.endpoint()).expect("plaintext transport");
        assert_eq!(
            keepalive_endpoint_count(),
            before + 2,
            "the TLS and plaintext constructors both apply the keepalive settings"
        );
    }

    #[test]
    fn a_panicking_call_task_reports_a_server_failure_and_keeps_the_transport_usable() {
        let server = TestServer::start(EchoOperation);
        let session = Session::connect_grpc_plaintext(server.endpoint()).expect("connect");
        inject_call_panic(1);

        let start = Instant::now();
        let error = session
            .request(1, hello_body(), Some(Duration::from_secs(5)))
            .expect_err("the panicking task reports an error");
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "the caller returns promptly instead of waiting out its deadline"
        );
        assert!(
            matches!(&error, IpcError::Server { code, .. } if code == "Internal"),
            "a task panic is a per-request transport server failure: {error}"
        );
        assert!(
            error.is_server_failure(),
            "a task panic stays a server failure"
        );

        let body = session
            .request(2, hello_body(), Some(WAIT))
            .expect("the session stays usable");
        assert!(
            matches!(&body, response::Body::Operation(operation) if operation.success),
            "the second request succeeds: {body:?}"
        );
    }

    #[test]
    fn the_transport_pins_the_module_before_the_first_spawn() {
        let server = TestServer::start(Echo);
        let _transport = GrpcTransport::connect_plaintext(server.endpoint()).expect("transport");
        assert!(
            crate::platform::pinned_sites() & (1 << crate::platform::PinSite::Transport as u32)
                != 0,
            "the transport pins the module before its first runtime thread"
        );
    }
}
