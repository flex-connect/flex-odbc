//! The generated `Sidecar` implementation: auth, cancel, and dispatch.

use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_server::Sidecar;
use flex_odbc_proto::tonic::codegen::async_trait;
use flex_odbc_proto::tonic::codegen::{Body, BoxFuture, Context, Poll, Service, StdError, http};
use flex_odbc_proto::tonic::metadata::MetadataMap;
use flex_odbc_proto::tonic::{Code, Request as TonicRequest, Response as TonicResponse, Status};
use flex_odbc_proto::{
    AttributeResponse, AuthConfigResponse, BrowseConnectResponse, CancelResponse,
    DescribeParamResponse, EnumerateResponse, GetInfoResponse, OperationResponse, OperationStatus,
    RefreshAuthResponse, Request, Response, request, response,
};

use crate::authorization::{
    AuthMethod, OperationClass, format_audit_line, governed_operation, request_context,
};
use crate::config::ServerConfig;
use crate::session::{BeginCallError, CallOutcome, EnsureSessionError, SessionSlot};

/// The protocol version the server answers with when it synthesizes a reply.
pub(crate) const PROTOCOL_VERSION: u32 = 1;

/// The fixed message a policy denial returns on the wire.
const DENIED_MESSAGE: &str = "Request denied by the server authorization policy";

/// Pre-decode bearer-token authorization around the generated service.
///
/// The check runs on the raw HTTP request headers, before tonic decodes the
/// protobuf body, so a large unauthenticated request is rejected without
/// allocating or parsing its body. `None` allows every request (mutual-TLS
/// listeners authenticate the channel at the TLS layer).
#[derive(Clone)]
pub(crate) struct AuthService<S> {
    inner: S,
    config: Arc<ServerConfig>,
}

impl<S> AuthService<S> {
    pub(crate) fn new(inner: S, config: Arc<ServerConfig>) -> Self {
        Self { inner, config }
    }
}

impl<S, B> Service<http::Request<B>> for AuthService<S>
where
    S: Service<
            http::Request<B>,
            Response = http::Response<flex_odbc_proto::tonic::body::Body>,
            Error = std::convert::Infallible,
        >,
    S::Future: Send + 'static,
    B: Body + Send + 'static,
    B::Error: Into<StdError> + Send + 'static,
{
    type Response = http::Response<flex_odbc_proto::tonic::body::Body>;
    type Error = std::convert::Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(context)
    }

    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        let authorized = match &self.config.token {
            None => true,
            Some(expected) => request
                .headers()
                .get(http::header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|presented| expected.authorizes(presented)),
        };
        if authorized {
            let future = self.inner.call(request);
            Box::pin(future)
        } else {
            Box::pin(async move {
                Ok(Status::unauthenticated("missing or invalid authorization token").into_http())
            })
        }
    }
}

impl<S: flex_odbc_proto::tonic::server::NamedService> flex_odbc_proto::tonic::server::NamedService
    for AuthService<S>
{
    const NAME: &'static str = S::NAME;
}

/// One channel's generated service. The slot holds exactly one session.
pub(crate) struct SidecarService {
    slot: Arc<SessionSlot>,
    config: Arc<ServerConfig>,
}

impl SidecarService {
    pub(crate) fn new(slot: Arc<SessionSlot>, config: Arc<ServerConfig>) -> Self {
        Self { slot, config }
    }

    fn authorize(&self, metadata: &MetadataMap) -> Result<(), Status> {
        let Some(expected) = &self.config.token else {
            return Ok(());
        };
        match metadata
            .get("authorization")
            .and_then(|value| value.to_str().ok())
        {
            Some(presented) if expected.authorizes(presented) => Ok(()),
            _ => Err(Status::unauthenticated(
                "missing or invalid authorization token",
            )),
        }
    }

    fn method(&self) -> AuthMethod {
        crate::authorization::auth_method(
            self.config.token.is_some(),
            self.config.tls.client_ca_pem.is_some(),
        )
    }

    #[allow(clippy::too_many_lines)]
    async fn dispatch(&self, request: Request) -> Result<Response, Status> {
        if request.protocol_version != PROTOCOL_VERSION {
            return Err(Status::new(
                Code::FailedPrecondition,
                "unsupported protocol_version",
            ));
        }

        match self.slot.ensure_session() {
            Ok(()) => {}
            Err(EnsureSessionError::Closed) => {
                return Err(Status::new(
                    Code::FailedPrecondition,
                    "the sidecar session is closed",
                ));
            }
            Err(EnsureSessionError::OverCap) => {
                return Err(Status::resource_exhausted(
                    "the server connection limit is reached",
                ));
            }
            Err(EnsureSessionError::CreateFailed) => {
                return Err(Status::internal("sidecar session creation failed"));
            }
        }

        if self.slot.is_closed() {
            return Err(Status::new(
                Code::FailedPrecondition,
                "the sidecar session is closed",
            ));
        }

        if let Some(request::Body::Cancel(cancel)) = &request.body {
            return Ok(self.cancel(request.request_id, cancel.target_request_id));
        }

        let request_id = request.request_id;
        let is_hello = matches!(request.body, Some(request::Body::Hello(_)));
        if is_hello && !self.slot.begin_hello() {
            return Err(Status::new(
                Code::FailedPrecondition,
                "a hello has already been handled on this channel",
            ));
        }
        // A handshake and the notification-only lifecycle frames are not data
        // requests (ADR 0002 decision 4), so they must not queue behind the
        // one-data-request rule; the handler mutex still serializes them.
        let is_data = !matches!(
            request.body,
            Some(
                request::Body::Hello(_)
                    | request::Body::FreeStmt(_)
                    | request::Body::Disconnect(_)
                    | request::Body::FreeConnect(_)
                    | request::Body::FreeEnv(_)
            )
        );
        let shape = reply_shape(&request);
        if let Some(policy) = &self.config.policy {
            match governed_operation(&request) {
                OperationClass::Unknown => {
                    return Err(Status::new(
                        Code::InvalidArgument,
                        "the request carries no operation",
                    ));
                }
                OperationClass::Exempt => {}
                OperationClass::Governed(operation) => {
                    let context =
                        request_context(self.method(), &self.config.principal, operation, &request);
                    let decision = crate::authorization::decide(policy.as_ref(), &context);
                    eprintln!("{}", format_audit_line(&decision, &context));
                    if !decision.is_allow() {
                        return Ok(error_response(request_id, shape, "42000", DENIED_MESSAGE));
                    }
                }
            }
        }

        let (guard, signal, token) = match self.slot.begin_call(request_id, is_data) {
            Ok(call) => call,
            Err(BeginCallError::DuplicateId) => {
                return Err(Status::new(
                    Code::FailedPrecondition,
                    "the request id is already in flight",
                ));
            }
            Err(BeginCallError::Busy) => {
                return Ok(error_response(
                    request_id,
                    shape,
                    "HY010",
                    "another data request is already in flight",
                ));
            }
            Err(BeginCallError::Closing) => {
                return Err(Status::new(
                    Code::FailedPrecondition,
                    "the sidecar session is closing",
                ));
            }
        };
        self.slot.touch();

        let slot = Arc::clone(&self.slot);
        let (result_tx, result_rx) = tokio::sync::oneshot::channel();
        // The guard moves into the blocking task so the data slot stays busy
        // until the handler really returns, even after a cancel or a dropped
        // client RPC answers the caller early. It is dropped before the reply
        // is handed to the async task: the client sends its next data request
        // as soon as it receives this reply, and a slot still held here would
        // reject that request as a second in-flight data request (`HY010`).
        tokio::task::spawn_blocking(move || {
            let outcome = slot.run_call(request, token);
            drop(guard);
            drop(result_tx.send(outcome));
        });

        let deadline = (!self.config.call_timeout.is_zero()).then_some(self.config.call_timeout);
        // Prefer the handler's own reply when both are ready. Dropping the
        // signal sender on normal completion must not be read as a
        // cancellation (`CancelSignal::cancelled` stays pending on a dropped
        // sender); a genuine cancel fires the signal while the handler is
        // still running, so the result branch is pending.
        let outcome = tokio::select! {
            biased;
            result = result_rx => WaitOutcome::Result(result),
            _ = signal.cancelled() => WaitOutcome::Cancelled,
            _ = wait_deadline(deadline) => WaitOutcome::Deadline,
        };

        self.slot.touch();

        match outcome {
            WaitOutcome::Deadline => {
                self.slot.cancel(request_id);
                Ok(error_response(
                    request_id,
                    shape,
                    "HYT00",
                    "the operation timed out",
                ))
            }
            WaitOutcome::Cancelled => Ok(error_response(
                request_id,
                shape,
                "HY008",
                "the operation was cancelled",
            )),
            WaitOutcome::Result(Ok(CallOutcome::Reply(reply))) => {
                let mut response = reply.response;
                if is_hello && let Some(response::Body::Hello(hello)) = &mut response.body {
                    hello.supports_cancel = self.config.advertise_cancel;
                }
                Ok(response)
            }
            WaitOutcome::Result(Ok(CallOutcome::Closed)) => Err(Status::new(
                Code::FailedPrecondition,
                "the sidecar session is closed",
            )),
            WaitOutcome::Result(Ok(CallOutcome::Panicked)) | WaitOutcome::Result(Err(_)) => {
                Err(Status::internal("sidecar handler panicked"))
            }
        }
    }

    fn cancel(&self, request_id: u64, target_request_id: u64) -> Response {
        // A cancel always reports success: with nothing in flight it "has no
        // effect" (ADR 0002 decision 5), including a target that already
        // finished. The slot records the trip when the target is still live.
        self.slot.cancel(target_request_id);
        Response {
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
        }
    }
}

#[async_trait]
impl Sidecar for SidecarService {
    async fn call(
        &self,
        request: TonicRequest<Request>,
    ) -> Result<TonicResponse<Response>, Status> {
        self.authorize(request.metadata())?;
        self.dispatch(request.into_inner())
            .await
            .map(TonicResponse::new)
    }
}

/// How the service's wait for a dispatched call ended.
enum WaitOutcome {
    Result(Result<CallOutcome, tokio::sync::oneshot::error::RecvError>),
    Cancelled,
    Deadline,
}

async fn wait_deadline(deadline: Option<Duration>) {
    match deadline {
        Some(timeout) => tokio::time::sleep(timeout).await,
        None => std::future::pending().await,
    }
}

/// The reply family a call belongs to, used to shape a cancelled or denied
/// reply.
#[derive(Clone, Copy)]
enum ReplyShape {
    Operation,
    GetInfo,
    DescribeParam,
    Attribute,
    AuthConfig,
    BrowseConnect,
    RefreshAuth,
    Enumerate,
}

fn reply_shape(request: &Request) -> ReplyShape {
    match &request.body {
        Some(request::Body::GetInfo(_)) => ReplyShape::GetInfo,
        Some(request::Body::DescribeParam(_)) => ReplyShape::DescribeParam,
        Some(request::Body::SetAttribute(_)) | Some(request::Body::GetAttribute(_)) => {
            ReplyShape::Attribute
        }
        Some(request::Body::AuthConfig(_)) => ReplyShape::AuthConfig,
        Some(request::Body::BrowseConnect(_)) => ReplyShape::BrowseConnect,
        Some(request::Body::RefreshAuth(_)) => ReplyShape::RefreshAuth,
        Some(request::Body::Enumerate(_)) => ReplyShape::Enumerate,
        _ => ReplyShape::Operation,
    }
}

/// The reply shape for a call the server rejects before it reaches the
/// handler: a cancellation that won the race, a policy denial, or a second
/// data request while one is in flight.
fn error_response(
    request_id: u64,
    shape: ReplyShape,
    sql_state: &str,
    error_message: &str,
) -> Response {
    let sql_state = sql_state.to_owned();
    let error_message = error_message.to_owned();
    let body = match shape {
        ReplyShape::GetInfo => response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state,
            error_message,
            value: None,
            diagnostics: Vec::new(),
        }),
        ReplyShape::DescribeParam => response::Body::DescribeParam(DescribeParamResponse {
            success: false,
            sql_state,
            error_message,
            parameter: None,
            diagnostics: Vec::new(),
        }),
        ReplyShape::Attribute => response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state,
            error_message,
            status: OperationStatus::Error as i32,
            value: None,
            diagnostics: Vec::new(),
        }),
        ReplyShape::AuthConfig => response::Body::AuthConfig(AuthConfigResponse {
            success: false,
            sql_state,
            error_message,
            ..AuthConfigResponse::default()
        }),
        ReplyShape::BrowseConnect => response::Body::BrowseConnect(BrowseConnectResponse {
            success: false,
            sql_state,
            error_message,
            complete: false,
            out_connection_string: String::new(),
            diagnostics: Vec::new(),
        }),
        ReplyShape::RefreshAuth => response::Body::RefreshAuth(RefreshAuthResponse {
            success: false,
            sql_state,
            error_message,
            diagnostics: Vec::new(),
        }),
        ReplyShape::Enumerate => response::Body::Enumerate(EnumerateResponse {
            supported: true,
            success: false,
            sql_state,
            error_message,
            ..EnumerateResponse::default()
        }),
        ReplyShape::Operation => response::Body::Operation(OperationResponse {
            success: false,
            sql_state,
            error_message,
            status: OperationStatus::Error as i32,
            ..OperationResponse::default()
        }),
    };
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc;
    use std::sync::{Condvar, Mutex};
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::{Duration, Instant};

    use flex_odbc_proto::AllocConnectRequest;

    use crate::config::TlsIdentity;
    use crate::session::{CancelToken, SessionHandler, SessionReply};

    fn test_config() -> Arc<ServerConfig> {
        Arc::new(ServerConfig {
            bind: "127.0.0.1:0".parse().expect("loopback address"),
            tls: TlsIdentity {
                cert_pem: Vec::new(),
                key_pem: Vec::new(),
                client_ca_pem: None,
            },
            token: None,
            idle_timeout: Duration::ZERO,
            principal: "test".to_owned(),
            policy: None,
            advertise_cancel: false,
            max_connections: 0,
            max_concurrent_streams: 0,
            concurrency_limit_per_connection: 0,
            tcp_keepalive: Duration::ZERO,
            http2_keepalive_interval: Duration::ZERO,
            http2_keepalive_timeout: Duration::ZERO,
            connected_idle_timeout: Duration::ZERO,
            call_timeout: Duration::ZERO,
        })
    }

    /// A handler that reports when it starts and then blocks until released.
    struct GatedHandler {
        started: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
    }

    impl SessionHandler for GatedHandler {
        fn call(&mut self, request: Request, _token: CancelToken) -> SessionReply {
            if let Some(started) = self.started.take() {
                started.send(()).unwrap_or(());
            }
            self.release.recv().unwrap_or(());
            SessionReply {
                response: Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id: request.request_id,
                    body: Some(response::Body::Operation(OperationResponse {
                        success: true,
                        ..OperationResponse::default()
                    })),
                },
                close: false,
            }
        }
    }

    /// A waker that records the data slot's in-flight count at every wakeup.
    struct RecordingWake {
        slot: Arc<SessionSlot>,
        counts: Arc<Mutex<Vec<usize>>>,
        signal: Arc<(Mutex<bool>, Condvar)>,
    }

    impl Wake for RecordingWake {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.counts
                .lock()
                .expect("the counts lock")
                .push(self.slot.in_flight_count());
            let (flag, condvar) = self.signal.as_ref();
            *flag.lock().expect("the signal lock") = true;
            condvar.notify_all();
        }
    }

    /// Wait for the next wakeup of the recording waker, bounded so a bug fails
    /// instead of hanging the suite.
    fn wait_for_wake(signal: &(Mutex<bool>, Condvar)) {
        let (flag, condvar) = signal;
        let mut woken = flag.lock().expect("the signal lock");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !*woken {
            let now = Instant::now();
            assert!(now < deadline, "the dispatch made no progress");
            let (next, _) = condvar
                .wait_timeout(woken, deadline - now)
                .expect("the signal lock");
            woken = next;
        }
        *woken = false;
    }

    #[test]
    fn the_data_slot_is_released_before_the_reply_is_delivered() {
        // A data request that finishes must free the one-data-request slot
        // before its reply can be observed. Otherwise the client, which sends
        // its next data request as soon as it reads the reply, races the guard
        // drop and is rejected with `HY010` (a second in-flight data request).
        //
        // The recording waker observes the slot at the instant the reply's
        // result future is woken: the oneshot sender wakes it synchronously
        // inside `send`, so on the buggy ordering (send, then drop the guard)
        // the first wakeup sees the slot still held.
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let slot = Arc::new(SessionSlot::new(Box::new(GatedHandler {
            started: Some(started_tx),
            release: release_rx,
        })));
        let service = SidecarService::new(Arc::clone(&slot), test_config());

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("the test runtime");
        let _entered = runtime.enter();

        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(request::Body::AllocConnect(AllocConnectRequest::default())),
        };
        let mut dispatch = Box::pin(service.dispatch(request));

        let signal = Arc::new((Mutex::new(false), Condvar::new()));
        let counts = Arc::new(Mutex::new(Vec::new()));
        let waker = Waker::from(Arc::new(RecordingWake {
            slot: Arc::clone(&slot),
            counts: Arc::clone(&counts),
            signal: Arc::clone(&signal),
        }));
        let mut context = Context::from_waker(&waker);

        // The first poll spawns the handler and registers the waker; the
        // handler is gated so the reply cannot race that registration.
        assert!(matches!(
            dispatch.as_mut().poll(&mut context),
            Poll::Pending
        ));
        started_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the handler started");

        release_tx.send(()).expect("release the handler");
        wait_for_wake(signal.as_ref());
        loop {
            match dispatch.as_mut().poll(&mut context) {
                Poll::Ready(result) => {
                    result.expect("the dispatch answers");
                    break;
                }
                Poll::Pending => wait_for_wake(signal.as_ref()),
            }
        }

        let counts = counts.lock().expect("the counts lock");
        assert_eq!(
            counts.first().copied(),
            Some(0),
            "the data slot must be free before the reply is delivered; wakeups saw {counts:?}"
        );
    }

    /// A handler that never runs in the cancellation tests.
    struct NoopHandler;

    impl SessionHandler for NoopHandler {
        fn call(&mut self, request: Request, _token: CancelToken) -> SessionReply {
            SessionReply {
                response: Response {
                    protocol_version: PROTOCOL_VERSION,
                    request_id: request.request_id,
                    body: Some(response::Body::Operation(OperationResponse::default())),
                },
                close: false,
            }
        }
    }

    #[test]
    fn a_finished_call_is_not_reported_as_cancelled() {
        // The normal completion path only drops the signal sender. The service
        // races that signal against the handler's result, so a dropped sender
        // must not read as a cancellation: otherwise a finished call answers
        // `HY008`.
        let slot = Arc::new(SessionSlot::new(Box::new(NoopHandler)));
        let (guard, signal, _token) = slot
            .begin_call(1, true)
            .unwrap_or_else(|_| panic!("begin the call"));
        drop(guard);

        let mut cancelled = Box::pin(signal.cancelled());
        let mut context = Context::from_waker(Waker::noop());
        assert!(
            matches!(cancelled.as_mut().poll(&mut context), Poll::Pending),
            "a dropped signal sender is a finished call, not a cancellation"
        );
    }

    #[test]
    fn a_cancelled_call_still_reports_cancellation() {
        let slot = Arc::new(SessionSlot::new(Box::new(NoopHandler)));
        let (guard, signal, _token) = slot
            .begin_call(1, true)
            .unwrap_or_else(|_| panic!("begin the call"));

        let mut cancelled = Box::pin(signal.cancelled());
        let mut context = Context::from_waker(Waker::noop());
        assert!(matches!(
            cancelled.as_mut().poll(&mut context),
            Poll::Pending
        ));

        assert!(slot.cancel(1), "the in-flight call is cancelled");
        assert!(
            matches!(cancelled.as_mut().poll(&mut context), Poll::Ready(())),
            "a real cancel must resolve the signal"
        );
        drop(guard);
    }
}
