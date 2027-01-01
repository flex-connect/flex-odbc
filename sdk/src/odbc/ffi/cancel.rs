//! Cancellation entrypoints.
//!
//! `SQLCancel` and `SQLCancelHandle` are out-of-band control calls: they read
//! the sidecar's in-flight record without taking the data round-trip slot and,
//! when the sidecar advertised support, write a `CancelRequest` and wait for its
//! acknowledgement (ADR 0002 decision 4). The host-side policy lives here as a
//! thin adapter; the in-flight record and frame exchange are in
//! `crate::sidecar`.

use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::handles;
use crate::odbc::*;
use crate::sidecar::{CancelOutcome, CancelTarget};
#[cfg(test)]
use crate::sync::MutexExt;

use super::common::{DbcCtx, DescCtx, EnvCtx, StmtCtx, guard_with_handle_allow_poisoned};

/// `SQLCancel`: cancel the statement's in-flight operation.
///
/// Delegates to the statement form of `SQLCancelHandle`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCancel(statement_handle: SQLHSTMT) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLCancel",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle_allow_poisoned(SQL_HANDLE_STMT, statement_handle, || {
                cancel_handle_impl(SQL_HANDLE_STMT, statement_handle)
            })
        },
        String::new,
    )
}

/// `SQLCancelHandle`: cancel an operation in flight on a connection or
/// statement handle.
///
/// An idle handle, or one with no matching operation in flight, is
/// `SQL_SUCCESS` and writes no frame. A valid environment or explicit
/// descriptor handle is `SQL_ERROR`/`HY092`; a freed, null, or unknown token,
/// or a handle that does not match `HandleType`, is `SQL_INVALID_HANDLE`. An
/// operation in flight when the sidecar did not advertise `supports_cancel` is
/// `SQL_ERROR`/`HYC00`, also without a frame. A cancel with support writes a
/// `CancelRequest` for the matching in-flight operation and maps a transport
/// failure or missed acknowledgement to `SQL_ERROR`/`08001`; the transport
/// abandons the in-flight calls, so the requests are lost but the session stays
/// usable. A cancelled original call reports `SQL_ERROR`/`HY008`.
/// `SQLCancelHandle(SQL_HANDLE_STMT, ...)` and `SQLCancel` share the statement
/// path.
///
/// The DBC form also cancels a connect in progress on that DBC. A host-side
/// consent or token wait has no sidecar round trip, so the cancel signals the
/// connection's connect window and writes no frame; the connect returns
/// `SQL_ERROR`/`HY008` without sending `connect`. An in-flight `auth_config` or
/// `connect` uses the out-of-band path above. While a connect is in progress
/// the cancel neither clears nor appends the DBC's diagnostic records (ADR 0009
/// decision 11).
///
/// A connected DBC's mid-session OAuth2 acquisition is a second host-side
/// window (ARC007). With no sidecar request in flight, the cancel signals that
/// window, returns `SQL_SUCCESS`, and touches no DBC diagnostic; the original
/// operation returns `SQL_ERROR`/`HY008` and sends no `refresh_auth` frame or
/// retry (ADR 0009 decision 6). Once the refresh or retry frame is in flight,
/// the ordinary connection-cancel rules above apply.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCancelHandle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLCancelHandle",
        handle_type,
        handle,
        || {
            guard_with_handle_allow_poisoned(handle_type, handle, || {
                cancel_handle_impl(handle_type, handle)
            })
        },
        move || format!("handle_type={handle_type}"),
    )
}

/// The body of `SQLCancelHandle`, shared with `SQLCancel`.
fn cancel_handle_impl(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    match handle_type {
        SQL_HANDLE_DBC => {
            let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(handle) else {
                return SQL_INVALID_HANDLE;
            };
            // A connect in progress owns the DBC's diagnostic records: on the
            // another-thread path SQLCancelHandle returns no records and must
            // neither clear nor append them (ADR 0009 decision 11).
            let in_connect = dbc.connect_cancel().in_progress();
            let env = dbc.env();
            let session = env.session_for_dbc(&dbc);
            let outcome = env.cancel_on(&session, || {
                CancelTarget::Connection(dbc.connection_id().get())
            });
            if in_connect {
                // A connect with a matching sidecar round trip in flight goes
                // through the ADR 0002 decision 4 out-of-band path. With nothing in
                // flight, the wait is host-side (consent or token acquisition)
                // and only the connect's own signal can wake it.
                if matches!(outcome, CancelOutcome::NoOperation) {
                    let _ = dbc.connect_cancel().signal();
                }
                match outcome {
                    CancelOutcome::NoOperation | CancelOutcome::Accepted => SQL_SUCCESS,
                    CancelOutcome::Unsupported
                    | CancelOutcome::Rejected { .. }
                    | CancelOutcome::Transport => SQL_ERROR,
                }
            } else {
                // A host-side OAuth2 acquisition has no sidecar request in
                // flight, so the cancel signals that window instead of writing
                // a frame. It returns `SQL_SUCCESS` and touches no DBC
                // diagnostic: the original operation owns the `HY008` record
                // (ARC007; ADR 0009 decisions 6 and 11).
                if matches!(outcome, CancelOutcome::NoOperation)
                    && dbc
                        .refresh_context()
                        .is_some_and(|context| context.signal_host_work())
                {
                    return SQL_SUCCESS;
                }
                finish(outcome, dbc.diags())
            }
        }
        SQL_HANDLE_STMT => {
            let Ok(StmtCtx { stmt, dbc, .. }) = StmtCtx::resolve(handle) else {
                return SQL_INVALID_HANDLE;
            };
            let env = dbc.env();
            let session = env.session_for_dbc(&dbc);
            let outcome = env.cancel_on(&session, || CancelTarget::Statement {
                connection_id: dbc.connection_id().get(),
                statement_id: handles::WireStmtId::from(stmt.handle()).get(),
            });
            // A `SQL_NEED_DATA` sequence has no request in flight, so a
            // statement cancel ends it in the host; the original operation owns
            // any diagnostic record.
            if matches!(outcome, CancelOutcome::NoOperation) {
                stmt.clear_data_at_execution();
                stmt.discard_streamed();
            }
            stmt.reset_diag_row_count();
            finish(outcome, stmt.diags())
        }
        // The reference reports `HY092` for a valid handle whose type
        // cancellation does not accept; a freed or unknown token is invalid.
        SQL_HANDLE_ENV => {
            let Ok(EnvCtx { env, .. }) = EnvCtx::resolve(handle) else {
                return SQL_INVALID_HANDLE;
            };
            env.diags().clear();
            env.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid handle type for cancellation",
            );
            SQL_ERROR
        }
        SQL_HANDLE_DESC => {
            let Ok(DescCtx { desc, .. }) = DescCtx::resolve(handle) else {
                return SQL_INVALID_HANDLE;
            };
            desc.diags().clear();
            desc.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid handle type for cancellation",
            );
            SQL_ERROR
        }
        _ => SQL_INVALID_HANDLE,
    }
}

/// Map a cancel outcome onto the ODBC SQLSTATE this layer reports.
///
/// `None` means the call succeeds. The transport keeps the server's state
/// verbatim, so this layer owns the `HYC00`/`08001` classification and the
/// empty-state `HY000` default.
pub(crate) fn cancel_sql_state(outcome: &CancelOutcome) -> Option<&str> {
    match outcome {
        CancelOutcome::NoOperation | CancelOutcome::Accepted => None,
        CancelOutcome::Unsupported => Some("HYC00"),
        CancelOutcome::Rejected { sql_state, .. } => Some(if sql_state.is_empty() {
            "HY000"
        } else {
            sql_state
        }),
        CancelOutcome::Transport => Some("08001"),
    }
}

/// Map a cancel outcome onto the caller's return code and diagnostics.
fn finish(outcome: CancelOutcome, diags: &DiagSink) -> SQLRETURN {
    let state = cancel_sql_state(&outcome).map(str::to_owned);
    match outcome {
        CancelOutcome::NoOperation | CancelOutcome::Accepted => SQL_SUCCESS,
        CancelOutcome::Unsupported => {
            diags.set(
                state.as_deref().unwrap_or("HYC00"),
                0,
                "The sidecar does not support cancellation",
            );
            SQL_ERROR
        }
        CancelOutcome::Rejected {
            message,
            diagnostics,
            ..
        } => {
            diags.set_reply(
                &diagnostics,
                crate::odbc::diag::DiagRecord::new(state.as_deref().unwrap_or("HY000"), 0, message),
                SQL_ERROR,
            );
            SQL_ERROR
        }
        CancelOutcome::Transport => {
            // The transport abandons the in-flight calls, so the requests are
            // lost but the session stays usable; a truly closed channel is
            // already marked dead.
            diags.set(
                state.as_deref().unwrap_or("08001"),
                0,
                "The sidecar did not acknowledge the cancellation",
            );
            SQL_ERROR
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse};
    use flex_odbc_proto::{
        AttributeResponse, AuthConfigResponse, AuthMethod, CancelResponse, HelloResponse,
        OAuth2Flow, OAuth2Provider, OperationResponse, Request, Response, request, response,
    };

    use super::*;
    use crate::config::test_support::TestDriverKey;
    use crate::config::{
        REGISTRY_PROTOCOL_TYPE, REGISTRY_TRANSPORT_ENDPOINT, REGISTRY_TRANSPORT_TLS_SERVER_NAME,
        REGISTRY_TRANSPORT_TOKEN_FILE,
    };
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::ipc::trust_roots::TrustRootsGuard;
    use crate::odbc::auth::{
        DeviceAuthorizationMode, ScriptedBrowser, ScriptedDeviceCodePresenter, ScriptedTransport,
        install_scripted_browser, install_scripted_device_code_presenter,
        install_scripted_transport, take_scripted_browser, take_scripted_device_code_clock,
        take_scripted_device_code_presenter, take_scripted_transport,
    };
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};
    use crate::odbc::ffi::connection::{SQLConnect, SQLDriverConnect, SQLSetConnectAttr};
    use crate::test_certs::TlsIdentity;

    const CONNECTION_ID: u64 = 7;
    const LOGIN_TIMEOUT_SECONDS: isize = 1;

    fn ansi(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    fn dbc_object(handle: SQLHANDLE) -> Arc<handles::Connection> {
        let id = handles::from_handle(handle).expect("handle");
        handles::get_dbc(handles::DbcId::from(id)).expect("dbc")
    }

    fn allocate() -> (SQLHANDLE, SQLHANDLE) {
        let mut env: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `env` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env) },
            SQL_SUCCESS
        );
        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and `env` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc) },
            SQL_SUCCESS
        );
        (env, dbc)
    }

    fn free_pair(env: SQLHANDLE, dbc: SQLHANDLE) {
        // SAFETY: both handles are live.
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env) }, SQL_SUCCESS);
    }

    fn connect_text(dbc: SQLHDBC, text: &str, completion: SQLUSMALLINT) -> SQLRETURN {
        let mut input = ansi(text);
        let mut output = [0u8; 4096];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the input is NUL-terminated, the output is writable for its
        // length, and the window handle is an opaque non-null value.
        unsafe {
            SQLDriverConnect(
                dbc,
                1234 as SQLHWND,
                input.as_mut_ptr(),
                SQL_NTS,
                output.as_mut_ptr(),
                output.len() as SQLSMALLINT,
                &mut length,
                completion,
            )
        }
    }

    fn spawn_connect(
        dbc: SQLHDBC,
        text: &str,
        completion: SQLUSMALLINT,
    ) -> std::thread::JoinHandle<SQLRETURN> {
        let token = dbc as usize;
        let text = text.to_owned();
        std::thread::spawn(move || connect_text(token as SQLHDBC, &text, completion))
    }

    fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if condition() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for {what}");
    }

    fn first_state(dbc: SQLHANDLE) -> Option<String> {
        dbc_object(dbc)
            .diags()
            .records()
            .first()
            .map(|record| record.state_str().to_owned())
    }

    /// A recorded pre-connect request kind and its connection id.
    #[derive(Clone, Debug)]
    struct Record {
        kind: &'static str,
        connection_id: Option<u64>,
    }

    /// A configurable test sidecar.
    struct MockSidecar {
        supports_cancel: bool,
        supports_auth_material: bool,
        supports_auth_config: bool,
        supports_integrated_auth: bool,
        supports_certificate_auth: bool,
        hold_auth_config: bool,
        auth_config_reply: AuthConfigResponse,
        records: Arc<Mutex<Vec<Record>>>,
        auth_config_started: Mutex<Option<mpsc::Sender<()>>>,
        cancelled: AtomicBool,
        cancel_notify: tokio::sync::Notify,
    }

    impl MockSidecar {
        fn new() -> Self {
            Self {
                supports_cancel: true,
                supports_auth_material: true,
                supports_auth_config: false,
                supports_integrated_auth: true,
                supports_certificate_auth: true,
                hold_auth_config: false,
                auth_config_reply: AuthConfigResponse {
                    success: true,
                    ..Default::default()
                },
                records: Arc::new(Mutex::new(Vec::new())),
                auth_config_started: Mutex::new(None),
                cancelled: AtomicBool::new(false),
                cancel_notify: tokio::sync::Notify::new(),
            }
        }

        fn records(&self) -> Arc<Mutex<Vec<Record>>> {
            Arc::clone(&self.records)
        }

        fn auth_config_started(&self) -> mpsc::Receiver<()> {
            let (sender, receiver) = mpsc::channel();
            *self.auth_config_started.lock_recover() = Some(sender);
            receiver
        }

        fn record(&self, kind: &'static str, connection_id: Option<u64>) {
            self.records.lock_recover().push(Record {
                kind,
                connection_id,
            });
        }

        async fn wait_for_cancel(&self) {
            loop {
                if self.cancelled.load(Ordering::SeqCst) {
                    return;
                }
                let notified = self.cancel_notify.notified();
                if self.cancelled.load(Ordering::SeqCst) {
                    return;
                }
                tokio::select! {
                    _ = notified => return,
                    _ = tokio::time::sleep(Duration::from_millis(5)) => {}
                }
            }
        }
    }

    fn operation(connection_id: u64) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: true,
            connection_id,
            ..Default::default()
        })
    }

    #[async_trait]
    impl SidecarService for MockSidecar {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, flex_odbc_proto::tonic::Status> {
            let mut request = request.into_inner();
            let request_id = request.request_id;
            let body = match request.body.take() {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "test".to_owned(),
                    supports_cancel: self.supports_cancel,
                    supports_auth_material: self.supports_auth_material,
                    supports_auth_config: self.supports_auth_config,
                    supports_integrated_auth: self.supports_integrated_auth,
                    supports_certificate_auth: self.supports_certificate_auth,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                    supports_output_parameters: false,
                    supports_bookmarks: false,
                    supports_set_pos: false,
                    supports_bulk_operations: false,
                    supports_enumeration: false,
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
                }),
                Some(request::Body::AllocConnect(_)) => {
                    self.record("alloc_connect", None);
                    operation(CONNECTION_ID)
                }
                Some(request::Body::AuthConfig(_)) => {
                    self.record("auth_config", None);
                    if let Some(sender) = self.auth_config_started.lock_recover().take() {
                        sender.send(()).unwrap_or(());
                    }
                    if self.hold_auth_config {
                        self.wait_for_cancel().await;
                    }
                    let reply = if self.cancelled.load(Ordering::SeqCst) {
                        AuthConfigResponse {
                            success: false,
                            sql_state: "HY008".to_owned(),
                            error_message: "Operation canceled".to_owned(),
                            ..Default::default()
                        }
                    } else {
                        self.auth_config_reply.clone()
                    };
                    response::Body::AuthConfig(reply)
                }
                Some(request::Body::Connect(connect)) => {
                    self.record("connect", Some(connect.connection_id));
                    operation(connect.connection_id)
                }
                Some(request::Body::Disconnect(disconnect)) => {
                    self.record("disconnect", Some(disconnect.connection_id));
                    operation(disconnect.connection_id)
                }
                Some(request::Body::FreeConnect(free)) => {
                    self.record("free_connect", Some(free.connection_id));
                    operation(free.connection_id)
                }
                Some(request::Body::SetAttribute(_)) => {
                    // A forwarded attribute set (the login timeout here) is
                    // accepted so the host records its deadline mirror.
                    response::Body::Attribute(AttributeResponse {
                        success: true,
                        ..Default::default()
                    })
                }
                Some(request::Body::Cancel(cancel)) => {
                    self.record("cancel", None);
                    self.cancelled.store(true, Ordering::SeqCst);
                    self.cancel_notify.notify_waiters();
                    response::Body::Cancel(CancelResponse {
                        target_request_id: cancel.target_request_id,
                        accepted: true,
                        success: true,
                        sql_state: String::new(),
                        error_message: String::new(),
                        diagnostics: Vec::new(),
                    })
                }
                _ => operation(CONNECTION_ID),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// Clears the process-global request seams after a test.
    struct Seams;

    impl Drop for Seams {
        fn drop(&mut self) {
            let _ = take_scripted_browser();
            let _ = take_scripted_transport();
            let _ = take_scripted_device_code_presenter();
            let _ = take_scripted_device_code_clock();
        }
    }

    fn begin_seams() -> Seams {
        let _ = take_scripted_browser();
        let _ = take_scripted_transport();
        let _ = take_scripted_device_code_presenter();
        let _ = take_scripted_device_code_clock();
        Seams
    }

    /// A TLS test server together with the driver key that reaches it, and the
    /// certificate material the key names. The fields stay alive for the
    /// test's duration.
    struct TestSidecar {
        _dir: tempfile::TempDir,
        _identity: TlsIdentity,
        _roots: TrustRootsGuard,
        _key: TestDriverKey,
        _server: TestServer,
    }

    fn start_sidecar(service: MockSidecar) -> TestSidecar {
        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(service, &identity, false);
        let dir = tempfile::tempdir().expect("tempdir");
        let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        let token = dir.path().join("token");
        std::fs::write(&token, b"test-token\n").expect("write the test token");
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, server.endpoint());
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost");
        key.set(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        TestSidecar {
            _dir: dir,
            _identity: identity,
            _roots: roots,
            _key: key,
            _server: server,
        }
    }

    /// An explicit authorization-code configuration with a long interactive
    /// bound, so only a cancel ends the consent wait within the test.
    fn authorization_code() -> String {
        "OAuth2ClientSecret=secret".to_owned()
    }

    fn device_code() -> String {
        "DSN=mock;".to_owned()
    }

    fn oauth2_provider(flow: OAuth2Flow) -> OAuth2Provider {
        OAuth2Provider {
            default_flow: flow as i32,
            authorization_endpoint: "https://authorize.example/authorize".to_owned(),
            token_endpoint: "https://token.example/token".to_owned(),
            device_authorization_endpoint: "https://device.example/device".to_owned(),
            default_client_id: "client".to_owned(),
            default_scope: "read".to_owned(),
            http_timeout_ms: 2000,
            interactive_timeout_ms: 30000,
            ..Default::default()
        }
    }

    fn oauth2_server(flow: OAuth2Flow) -> MockSidecar {
        let mut server = MockSidecar::new();
        server.supports_auth_config = true;
        server.auth_config_reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: Some(oauth2_provider(flow)),
            ..Default::default()
        };
        server
    }

    #[test]
    fn a_db_cancel_interrupts_the_authorization_code_consent_wait() {
        let _seams = begin_seams();
        let server = oauth2_server(OAuth2Flow::Oauth2FlowAuthorizationCode);
        let _server = start_sidecar(server);
        let browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(ScriptedTransport::new());

        let (env, dbc) = allocate();
        let thread = spawn_connect(dbc as SQLHDBC, &authorization_code(), SQL_DRIVER_COMPLETE);
        wait_until("the consent browser launch", || {
            !browser.launched().is_empty()
        });

        let started = Instant::now();
        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the cancel must wake the consent wait promptly"
        );
        assert_eq!(first_state(dbc).as_deref(), Some("HY008"));
        assert!(!dbc_object(dbc).is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn a_db_cancel_interrupts_device_code_polling() {
        let _seams = begin_seams();
        let server = oauth2_server(OAuth2Flow::Oauth2FlowDeviceCode);
        let _server = start_sidecar(server);
        let presenter = install_scripted_device_code_presenter(ScriptedDeviceCodePresenter::new());
        let _ = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(
            ScriptedTransport::new().device_authorization(DeviceAuthorizationMode::Success),
        );

        let (env, dbc) = allocate();
        let thread = spawn_connect(dbc as SQLHDBC, &device_code(), SQL_DRIVER_COMPLETE);
        wait_until("the device-code prompt", || {
            !presenter.presented().is_empty()
        });

        let started = Instant::now();
        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the cancel must wake the device-code wait promptly"
        );
        assert_eq!(first_state(dbc).as_deref(), Some("HY008"));
        assert!(!dbc_object(dbc).is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn a_db_cancel_before_connect_request_sends_no_connect() {
        let _seams = begin_seams();
        let server = oauth2_server(OAuth2Flow::Oauth2FlowAuthorizationCode);
        let records = server.records();
        let _server = start_sidecar(server);
        let browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(ScriptedTransport::new());

        let (env, dbc) = allocate();
        let thread = spawn_connect(dbc as SQLHDBC, &authorization_code(), SQL_DRIVER_COMPLETE);
        wait_until("the consent browser launch", || {
            !browser.launched().is_empty()
        });
        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
        assert_eq!(first_state(dbc).as_deref(), Some("HY008"));

        let before_retry = records.lock_recover().clone();
        assert!(
            !before_retry.iter().any(|record| record.kind == "connect"),
            "a cancelled connect sends no connect request: {before_retry:?}"
        );
        assert!(
            !before_retry
                .iter()
                .any(|record| record.kind == "disconnect" || record.kind == "free_connect"),
            "a cancelled connect sends no disconnect or free_connect: {before_retry:?}"
        );

        // A later connect on the same DBC succeeds and reuses the
        // alloc_connect id.
        assert_eq!(
            connect_text(dbc as SQLHDBC, "DSN=mock;UID=u;PWD=p", SQL_DRIVER_NOPROMPT),
            SQL_SUCCESS
        );
        assert!(dbc_object(dbc).is_connected());
        let after_retry = records.lock_recover().clone();
        let connect = after_retry
            .iter()
            .find(|record| record.kind == "connect")
            .expect("the retry sends a connect request");
        assert_eq!(connect.connection_id, Some(CONNECTION_ID));
        free_pair(env, dbc);
    }

    #[test]
    fn a_db_cancel_that_loses_the_race_leaves_the_connect_successful() {
        let _seams = begin_seams();
        let server = MockSidecar::new();
        let _server = start_sidecar(server);

        let (env, dbc) = allocate();
        assert_eq!(
            connect_text(dbc as SQLHDBC, "DSN=mock;", SQL_DRIVER_NOPROMPT),
            SQL_SUCCESS
        );
        // The connect already completed, so the cancel is advisory.
        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert!(dbc_object(dbc).is_connected());
        assert!(dbc_object(dbc).diags().records().is_empty());
        free_pair(env, dbc);
    }

    #[test]
    fn a_db_cancel_with_no_connect_in_progress_is_advisory_success() {
        let _seams = begin_seams();
        let server = MockSidecar::new();
        let records = server.records();
        let _server = start_sidecar(server);

        let (env, dbc) = allocate();
        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert!(dbc_object(dbc).diags().records().is_empty());
        assert!(
            !records
                .lock_recover()
                .iter()
                .any(|record| record.kind == "cancel"),
            "an idle cancel writes no frame"
        );
        free_pair(env, dbc);
    }

    #[test]
    fn a_db_cancel_during_an_auth_config_round_trip_maps_support() {
        // The SQLSTATE classification of the unsupported outcome is HYC00.
        assert_eq!(
            cancel_sql_state(&crate::sidecar::CancelOutcome::Unsupported),
            Some("HYC00")
        );

        // Supported: the cancel frame wins and the original call reports HY008.
        {
            let _seams = begin_seams();
            let mut server = MockSidecar::new();
            server.supports_auth_config = true;
            server.hold_auth_config = true;
            let started = server.auth_config_started();
            let records = server.records();
            let _server = start_sidecar(server);

            let (env, dbc) = allocate();
            // SAFETY: `value_pointer` is the integer login timeout and the DBC
            // is live; the string length is unused.
            assert_eq!(
                unsafe {
                    SQLSetConnectAttr(
                        dbc as SQLHDBC,
                        SQL_ATTR_LOGIN_TIMEOUT,
                        LOGIN_TIMEOUT_SECONDS as SQLPOINTER,
                        0,
                    )
                },
                SQL_SUCCESS
            );
            let thread = spawn_connect(dbc as SQLHDBC, &authorization_code(), SQL_DRIVER_COMPLETE);
            started.recv_timeout(WAIT).expect("auth_config in flight");
            // SAFETY: the DBC is live and used as an opaque token.
            assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
            assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
            assert_eq!(first_state(dbc).as_deref(), Some("HY008"));
            let records = records.lock_recover().clone();
            assert!(records.iter().any(|record| record.kind == "cancel"));
            assert!(!records.iter().any(|record| record.kind == "connect"));
            free_pair(env, dbc);
        }

        // Unsupported: no frame is written and the original call keeps its own
        // login deadline.
        {
            let _seams = begin_seams();
            let mut server = MockSidecar::new();
            server.supports_cancel = false;
            server.supports_auth_config = true;
            server.hold_auth_config = true;
            let started = server.auth_config_started();
            let records = server.records();
            let _server = start_sidecar(server);

            let (env, dbc) = allocate();
            // SAFETY: as above.
            assert_eq!(
                unsafe {
                    SQLSetConnectAttr(
                        dbc as SQLHDBC,
                        SQL_ATTR_LOGIN_TIMEOUT,
                        LOGIN_TIMEOUT_SECONDS as SQLPOINTER,
                        0,
                    )
                },
                SQL_SUCCESS
            );
            let thread = spawn_connect(dbc as SQLHDBC, &authorization_code(), SQL_DRIVER_COMPLETE);
            started.recv_timeout(WAIT).expect("auth_config in flight");
            // SAFETY: the DBC is live and used as an opaque token.
            assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_ERROR);
            assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
            assert_eq!(
                first_state(dbc).as_deref(),
                Some("HYT00"),
                "the original connect keeps its deadline"
            );
            assert!(
                !records
                    .lock_recover()
                    .iter()
                    .any(|record| record.kind == "cancel"),
                "an unsupported cancel writes no frame"
            );
            free_pair(env, dbc);
        }
    }

    #[test]
    fn a_db_cancel_does_not_write_connect_diagnostics() {
        let _seams = begin_seams();
        let server = oauth2_server(OAuth2Flow::Oauth2FlowAuthorizationCode);
        let _server = start_sidecar(server);
        let browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(ScriptedTransport::new());

        let (env, dbc) = allocate();
        let thread = spawn_connect(dbc as SQLHDBC, &authorization_code(), SQL_DRIVER_COMPLETE);
        wait_until("the consent browser launch", || {
            !browser.launched().is_empty()
        });
        assert!(dbc_object(dbc).diags().records().is_empty());

        // SAFETY: the DBC is live and used as an opaque token.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        // The cancel thread adds no record: any record present is the
        // connect's own HY008.
        let states: Vec<String> = dbc_object(dbc)
            .diags()
            .records()
            .into_iter()
            .map(|record| record.state_str().to_owned())
            .collect();
        assert!(
            states.is_empty() || states == ["HY008".to_owned()],
            "{states:?}"
        );

        assert_eq!(thread.join().expect("connect thread"), SQL_ERROR);
        let records = dbc_object(dbc).diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY008");
        free_pair(env, dbc);
    }

    #[test]
    fn sqlconnect_and_noprompt_do_not_open_a_consent_wait() {
        let _seams = begin_seams();
        let mut server = MockSidecar::new();
        server.supports_auth_config = true;
        server.auth_config_reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: Some(OAuth2Provider {
                authorization_endpoint: "https://authorize.example/authorize".to_owned(),
                token_endpoint: "https://token.example/token".to_owned(),
                default_client_id: "client".to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let records = server.records();
        let _server = start_sidecar(server);
        let browser = install_scripted_browser(ScriptedBrowser::silent());
        let _transport = install_scripted_transport(ScriptedTransport::new());

        // `SQLConnect` selects OAuth2 from the sidecar provider; NOPROMPT
        // carries an explicit OAuth2 family. Neither may open a consent wait.
        let (env, dbc) = allocate();
        let mut server_name = ansi("mock");
        // SAFETY: the argument is a NUL-terminated buffer and the handle is
        // live; the user and authentication pointers are null with zero length.
        assert_eq!(
            unsafe {
                SQLConnect(
                    dbc as SQLHDBC,
                    server_name.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        assert_eq!(first_state(dbc).as_deref(), Some("28000"));

        let (env2, dbc2) = allocate();
        assert_eq!(
            connect_text(dbc2 as SQLHDBC, &authorization_code(), SQL_DRIVER_NOPROMPT),
            SQL_ERROR
        );
        assert_eq!(first_state(dbc2).as_deref(), Some("28000"));

        assert!(
            browser.launched().is_empty(),
            "neither entrypoint may open a consent wait"
        );
        assert!(
            !records
                .lock_recover()
                .iter()
                .any(|record| record.kind == "connect"),
            "no connect request is sent before interactive consent"
        );
        free_pair(env, dbc);
        free_pair(env2, dbc2);
    }

    /// A host-only environment with one statement, so cancellation reads a
    /// live handle without a sidecar. The returned key points configuration
    /// discovery at an empty HKCU root, so a real installed driver key never
    /// launches a sidecar; it must outlive the handles.
    fn host_only_statement() -> (TestDriverKey, SQLHANDLE, SQLHANDLE, SQLHANDLE) {
        let key = TestDriverKey::empty();
        let (env, dbc) = allocate();
        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let stmt_id = handles::alloc_stmt(handles::DbcId::from(dbc_id)).expect("statement");
        (key, env, dbc, handles::to_handle(stmt_id.get()))
    }

    #[test]
    fn cancel_handle_stmt_ends_a_need_data_sequence() {
        let (_key, env, dbc, statement_handle) = host_only_statement();
        let stmt_id = handles::from_handle(statement_handle).expect("statement handle");
        let stmt = handles::get_stmt(handles::StmtId::from(stmt_id)).expect("statement");
        stmt.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));
        assert!(
            stmt.has_data_at_execution(),
            "the statement is in need-data"
        );

        // SAFETY: the statement handle is live and the type matches.
        let return_code = unsafe { SQLCancelHandle(SQL_HANDLE_STMT, statement_handle) };
        assert_eq!(return_code, SQL_SUCCESS, "cancelling need-data succeeds");
        assert!(
            !stmt.has_data_at_execution(),
            "a statement cancel ends the data-at-execution sequence"
        );

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, statement_handle),
            SQL_SUCCESS
        );
        free_pair(env, dbc);
    }

    #[test]
    fn cancel_leaves_the_original_operation_diagnostics_in_place() {
        // Both the statement and the connection branch must leave the record
        // the original operation owns untouched.
        let (_key, env, dbc, statement_handle) = host_only_statement();
        let stmt_id = handles::from_handle(statement_handle).expect("statement handle");
        let stmt = handles::get_stmt(handles::StmtId::from(stmt_id)).expect("statement");
        stmt.diags().set("HY008", 0, "Operation canceled");
        let dbc_object = dbc_object(dbc);
        dbc_object.diags().set("HY008", 0, "Operation canceled");

        // SAFETY: both handles are live and their types match.
        unsafe {
            assert_eq!(
                SQLCancelHandle(SQL_HANDLE_STMT, statement_handle),
                SQL_SUCCESS
            );
            assert_eq!(SQLCancelHandle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        }

        for (what, records) in [
            ("statement", stmt.diags().records()),
            ("connection", dbc_object.diags().records()),
        ] {
            assert_eq!(
                records.len(),
                1,
                "the {what} cancel must not clear the original operation's record"
            );
            assert_eq!(records[0].state_str(), "HY008", "{what} record");
        }

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, statement_handle),
            SQL_SUCCESS
        );
        free_pair(env, dbc);
    }

    #[test]
    fn cancel_succeeds_on_a_poisoned_handle() {
        let (_key, env, dbc, statement_handle) = host_only_statement();
        let stmt_id = handles::from_handle(statement_handle).expect("statement handle");
        let stmt = handles::get_stmt(handles::StmtId::from(stmt_id)).expect("statement");
        stmt.poison();

        // SAFETY: the statement handle is live and the type matches.
        assert_eq!(unsafe { SQLCancel(statement_handle) }, SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLCancelHandle(SQL_HANDLE_STMT, statement_handle) },
            SQL_SUCCESS
        );

        // A poisoned statement with an async operation in flight is still
        // cancellable: the cancel is out of band and must not be gated.
        assert!(stmt.begin_async(crate::odbc::async_exec::EntryFunction::SqlExecDirect));
        // SAFETY: the statement handle is live and the type matches.
        assert_eq!(unsafe { SQLCancel(statement_handle) }, SQL_SUCCESS);
        stmt.finish_async(SQL_ERROR);

        let dbc_object = dbc_object(dbc);
        dbc_object.poison();
        // SAFETY: the connection handle is live and the type matches.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, statement_handle),
            SQL_SUCCESS
        );
        free_pair(env, dbc);
    }

    #[test]
    fn cancel_outcomes_map_to_sqlstates_in_the_odbc_layer() {
        assert_eq!(cancel_sql_state(&CancelOutcome::NoOperation), None);
        assert_eq!(cancel_sql_state(&CancelOutcome::Accepted), None);
        assert_eq!(cancel_sql_state(&CancelOutcome::Unsupported), Some("HYC00"));

        let rejected = |state: &str| CancelOutcome::Rejected {
            sql_state: state.to_owned(),
            message: String::new(),
            diagnostics: Vec::new(),
        };
        assert_eq!(cancel_sql_state(&rejected("")), Some("HY000"));
        assert_eq!(cancel_sql_state(&rejected("08003")), Some("08003"));
        assert_eq!(cancel_sql_state(&CancelOutcome::Transport), Some("08001"));
    }
}
