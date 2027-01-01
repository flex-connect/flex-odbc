/// Test doubles for the sidecar client/connector seam (ADR 0024 decision 4).
pub(crate) use inner::*;

#[cfg(test)]
mod inner {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use flex_odbc_proto::{GetInfoValue, Response, request, response};

    use super::super::{
        AuthCapabilities, CallDeadline, CancelOutcome, CancelTarget, IpcError, NotifyOutcome,
        SidecarCapabilities, SidecarClient, SidecarConnector, SidecarError,
        TeardownFailureReporter,
    };
    use crate::session::lock;
    use crate::transport::GrpcClientPlan;

    type RequestCallback = Arc<dyn Fn(&request::Body) + Send + Sync>;

    /// A scripted, transport-free [`SidecarClient`] for domain tests.
    pub(crate) struct FakeSidecarClient {
        replies: std::sync::Mutex<VecDeque<Result<response::Body, IpcError>>>,
        requests: std::sync::Mutex<Vec<(u64, request::Body)>>,
        capabilities: std::sync::Mutex<SidecarCapabilities>,
        info_values: std::sync::Mutex<Vec<GetInfoValue>>,
        auth_capabilities: std::sync::Mutex<AuthCapabilities>,
        cancel_outcome: std::sync::Mutex<CancelOutcome>,
        notify_outcome: std::sync::Mutex<Option<NotifyOutcome>>,
        notify_outcomes: std::sync::Mutex<VecDeque<NotifyOutcome>>,
        deferred_reporters: std::sync::Mutex<VecDeque<(&'static str, TeardownFailureReporter)>>,
        on_request: std::sync::Mutex<Option<RequestCallback>>,
        shutdowns: AtomicUsize,
        dead: AtomicBool,
    }

    impl FakeSidecarClient {
        pub(crate) fn new() -> Self {
            Self {
                replies: std::sync::Mutex::new(VecDeque::new()),
                requests: std::sync::Mutex::new(Vec::new()),
                capabilities: std::sync::Mutex::new(SidecarCapabilities::default()),
                info_values: std::sync::Mutex::new(Vec::new()),
                auth_capabilities: std::sync::Mutex::new(AuthCapabilities::default()),
                cancel_outcome: std::sync::Mutex::new(CancelOutcome::NoOperation),
                notify_outcome: std::sync::Mutex::new(None),
                notify_outcomes: std::sync::Mutex::new(VecDeque::new()),
                deferred_reporters: std::sync::Mutex::new(VecDeque::new()),
                on_request: std::sync::Mutex::new(None),
                shutdowns: AtomicUsize::new(0),
                dead: AtomicBool::new(false),
            }
        }

        /// Run `callback` when a request is recorded, before its reply is
        /// popped. Lets a test mutate host state between fan-out turns.
        pub(crate) fn set_on_request(
            &self,
            callback: impl Fn(&request::Body) + Send + Sync + 'static,
        ) {
            *lock(&self.on_request) = Some(Arc::new(callback));
        }

        pub(crate) fn push_reply(&self, body: response::Body) {
            lock(&self.replies).push_back(Ok(body));
        }

        pub(crate) fn push_failure(&self, error: IpcError) {
            lock(&self.replies).push_back(Err(error));
        }

        pub(crate) fn set_cancel_outcome(&self, outcome: CancelOutcome) {
            *lock(&self.cancel_outcome) = outcome;
        }

        pub(crate) fn set_notify_outcome(&self, outcome: NotifyOutcome) {
            *lock(&self.notify_outcome) = Some(outcome);
        }

        /// Queue a notify outcome consumed before the single `set_notify_outcome`
        /// slot, in call order.
        pub(crate) fn push_notify_outcome(&self, outcome: NotifyOutcome) {
            lock(&self.notify_outcomes).push_back(outcome);
        }

        /// Whether a `Deferred` notify captured a reporter waiting to fire.
        pub(crate) fn has_deferred_reporter(&self) -> bool {
            !lock(&self.deferred_reporters).is_empty()
        }

        /// Simulate the deferred flush failing for the oldest captured notice.
        pub(crate) fn fire_deferred_reporter(&self, error: &IpcError) {
            if let Some((frame, report)) = lock(&self.deferred_reporters).pop_front() {
                report(frame, Some(error));
            }
        }

        /// Simulate the deferred flush succeeding for the oldest captured
        /// notice.
        pub(crate) fn fire_deferred_success(&self) {
            if let Some((frame, report)) = lock(&self.deferred_reporters).pop_front() {
                report(frame, None);
            }
        }

        pub(crate) fn set_auth_capabilities(&self, auth: AuthCapabilities) {
            *lock(&self.auth_capabilities) = auth;
        }

        pub(crate) fn shutdown_count(&self) -> usize {
            self.shutdowns.load(Ordering::SeqCst)
        }

        pub(crate) fn requests(&self) -> Vec<(u64, request::Body)> {
            lock(&self.requests).clone()
        }

        fn record(&self, request_id: u64, body: request::Body) {
            let callback = lock(&self.on_request).clone();
            if let Some(callback) = callback {
                callback(&body);
            }
            lock(&self.requests).push((request_id, body));
        }

        fn reply(&self) -> Result<response::Body, IpcError> {
            lock(&self.replies)
                .pop_front()
                .unwrap_or(Err(IpcError::Closed))
        }
    }

    impl SidecarClient for FakeSidecarClient {
        fn request(
            &self,
            request_id: u64,
            body: request::Body,
            _deadline: Option<Duration>,
        ) -> Result<response::Body, IpcError> {
            self.record(request_id, body);
            self.reply()
        }

        fn request_until(
            &self,
            request_id: u64,
            body: request::Body,
            _deadline: CallDeadline,
        ) -> Result<response::Body, IpcError> {
            self.record(request_id, body);
            self.reply()
        }

        fn request_until_queued(
            &self,
            request_id: u64,
            body: request::Body,
            deadline: CallDeadline,
            queued: Option<crate::session::QueuedRequest>,
        ) -> Result<response::Body, IpcError> {
            if queued.as_ref().is_some_and(|queued| queued.is_cancelled()) {
                return Err(IpcError::Cancelled);
            }
            self.request_until(request_id, body, deadline)
        }

        fn request_internal(
            &self,
            request_id: u64,
            body: request::Body,
            _deadline: CallDeadline,
            _connection_id: u64,
        ) -> Result<response::Body, IpcError> {
            self.record(request_id, body);
            self.reply()
        }

        fn notify(
            &self,
            request_id: u64,
            body: request::Body,
            _deadline: Option<Instant>,
            frame: &'static str,
            report: TeardownFailureReporter,
        ) -> NotifyOutcome {
            self.record(request_id, body);
            let outcome = lock(&self.notify_outcomes).pop_front().unwrap_or_else(|| {
                lock(&self.notify_outcome)
                    .take()
                    .unwrap_or(NotifyOutcome::Sent)
            });
            if matches!(outcome, NotifyOutcome::Deferred) {
                lock(&self.deferred_reporters).push_back((frame, report));
            }
            outcome
        }

        fn cancel(&self, _request_id: u64, _target: CancelTarget) -> CancelOutcome {
            lock(&self.cancel_outcome).clone()
        }

        fn shutdown(&self) {
            self.shutdowns.fetch_add(1, Ordering::SeqCst);
            self.dead.store(true, Ordering::SeqCst);
        }

        fn capabilities(&self) -> SidecarCapabilities {
            lock(&self.capabilities).clone()
        }

        fn install_capabilities(&self, capabilities: SidecarCapabilities) {
            *lock(&self.capabilities) = capabilities;
        }

        fn get_info_values(&self) -> Vec<GetInfoValue> {
            lock(&self.info_values).clone()
        }

        fn install_get_info_values(&self, values: Vec<GetInfoValue>) {
            *lock(&self.info_values) = values;
        }

        fn auth_capabilities(&self) -> AuthCapabilities {
            *lock(&self.auth_capabilities)
        }

        fn session_is_dead(&self) -> bool {
            self.dead.load(Ordering::SeqCst)
        }

        fn dispatch_for_test(&self, response: Response) {
            if let Some(body) = response.body {
                self.push_reply(body);
            }
        }

        fn dispatch_failure_for_test(&self, error: IpcError) {
            self.push_failure(error);
        }
    }

    /// A connector that returns one shared fake client and records each plan.
    pub(crate) struct FakeSidecarConnector {
        client: Arc<dyn SidecarClient>,
        plans: std::sync::Mutex<Vec<GrpcClientPlan>>,
    }

    impl FakeSidecarConnector {
        pub(crate) fn new(client: Arc<dyn SidecarClient>) -> Self {
            Self {
                client,
                plans: std::sync::Mutex::new(Vec::new()),
            }
        }

        pub(crate) fn plans(&self) -> Vec<GrpcClientPlan> {
            lock(&self.plans).clone()
        }
    }

    impl SidecarConnector for FakeSidecarConnector {
        fn connect(&self, plan: &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError> {
            lock(&self.plans).push(plan.clone());
            Ok(Arc::clone(&self.client))
        }
    }
}
