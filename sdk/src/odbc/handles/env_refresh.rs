//! Connection-scoped data requests with auth-refresh retry and queued-marker
//! hooks.

use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{request, response, zeroize_body};

use crate::error::IpcError;

use super::env::{Session, request_target};
use super::{Connection, Environment};

impl Environment {
    /// Send one data request on the DBC's bound session, refreshing once on a
    /// `28000` when both sides support it.
    pub fn request_with_refresh(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        self.request_with_refresh_after_enqueue(dbc, build, deadline, || {})
    }

    /// Send one data request on the DBC's bound session like
    /// [`Self::request_with_refresh`], running `after_enqueue` after the
    /// request's queued marker is registered and before the environment's
    /// request slot is acquired.
    pub fn request_with_refresh_after_enqueue(
        &self,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        after_enqueue: impl FnOnce(),
    ) -> Result<response::Body, IpcError> {
        let session = self.session_for_dbc(dbc);
        self.request_with_refresh_on_after_enqueue(&session, dbc, build, deadline, after_enqueue)
    }

    pub(crate) fn request_with_refresh_on(
        &self,
        session: &Arc<Session>,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        self.request_with_refresh_on_after_enqueue(session, dbc, build, deadline, || {})
    }

    pub(crate) fn request_with_refresh_on_after_enqueue(
        &self,
        session: &Arc<Session>,
        dbc: &Connection,
        build: impl FnOnce(u64) -> request::Body,
        deadline: Option<Duration>,
        after_enqueue: impl FnOnce(),
    ) -> Result<response::Body, IpcError> {
        let deadline = self.call_deadline_on(deadline);
        let connection_id = dbc.connection_id().get();
        let mut body = build(connection_id);
        let mut queued = request_target(&body).map(|target| session.enqueue_queued(target));
        after_enqueue();
        let active = match self.acquire_on(session, deadline) {
            Ok(active) => active,
            Err(error) => {
                zeroize_body(&mut body);
                return Err(error);
            }
        };
        self.flush_teardown_orphans(session, Some(dbc));
        let refresh = dbc.refresh_context();
        let sidecar = &active.sidecar;
        let send = |body: request::Body, internal: bool| {
            let request_id = session.next_request_id();
            if internal {
                sidecar.request_internal(request_id, body, deadline, connection_id)
            } else {
                sidecar.request_until_queued(request_id, body, deadline, queued.take())
            }
        };
        let (result, _cloned) = crate::odbc::auth::RetryPolicy::run(
            connection_id,
            refresh.as_deref(),
            sidecar.capabilities().supports_auth_refresh,
            body,
            send,
            || sidecar.shutdown(),
        );
        result
    }
}
