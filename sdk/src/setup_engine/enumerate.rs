//! Database and schema enumeration for the setup dialog (ADR 0019).
//!
//! The service runs one transient host-internal environment -> sidecar ->
//! connection -> connect -> `enumerate` frame -> free cycle. It reuses the
//! setup dialog Test lifecycle ([`crate::odbc::connect`]) and never touches a
//! handle registry entry, an export, or a user-visible handle. Every path frees
//! the connection (when one was allocated) before the environment so the
//! sidecar is reaped.
//!
//! The sidecar's `HelloResponse.supports_enumeration` bit is the capability
//! gate: without it no connection request and no `EnumerateRequest` are sent.
//! All failures are informational; the caller keeps the dialog usable.

use std::time::Duration;

/// The host's default cap when the caller passes `max_items == 0`.
pub const DEFAULT_MAX_ITEMS: u32 = 1_024;

/// The default upper bound on one probe.
pub const DEFAULT_ENUMERATE_TIMEOUT: Duration = Duration::from_secs(10);

/// The list a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumerateScope {
    Databases,
    Schemas,
}

/// The request bounds: `max_items == 0` means [`DEFAULT_MAX_ITEMS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnumerateLimits {
    pub max_items: u32,
    /// Bounds the whole probe, independent of any ODBC timeout attribute.
    pub deadline: Duration,
}

impl Default for EnumerateLimits {
    fn default() -> Self {
        Self {
            max_items: 0,
            deadline: DEFAULT_ENUMERATE_TIMEOUT,
        }
    }
}

/// The result of one probe. Never carries a dial value or a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerateOutcome {
    /// The sidecar did not advertise the capability, or the scope is not
    /// supported. Never an error.
    Unsupported,
    Enumerated {
        names: Vec<String>,
        truncated: bool,
    },
    /// A live attempt failed. Informational; never blocks setup.
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{
        AuthMaterial, EnumerateResponse, EnumerateScope as WireScope, HelloResponse,
        OperationResponse, Request, Response, auth_material, request, response,
    };

    use super::*;
    use crate::config::{DriverConfig, GrpcAuthKeys};
    use crate::error::ConfigError;
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::ipc::trust_roots::TrustRootsGuard;
    use crate::odbc::enumerate::{enumerate, enumerate_resolved};
    use crate::sync::MutexExt;
    use crate::test_certs::TlsIdentity;

    /// What the scripted sidecar answers to `enumerate`.
    #[derive(Clone)]
    enum Script {
        Reply(EnumerateResponse),
        WrongVariant,
        EmptyBody,
        FrameError,
        Hang(Duration),
    }

    #[derive(Clone, Copy)]
    enum ConnectReply {
        Success,
        Failure {
            sql_state: &'static str,
            message: &'static str,
        },
        /// Accept the frame, then stall before answering it.
        Hang(Duration),
    }

    struct State {
        supports_enumeration: bool,
        connect: ConnectReply,
        script: Script,
        frames: Vec<&'static str>,
        hello_enumeration: Vec<bool>,
        connection_strings: Vec<String>,
        connect_auths: Vec<Option<AuthMaterial>>,
        enumerations: Vec<(u64, i32, u32)>,
    }

    struct Scripted {
        state: Arc<Mutex<State>>,
    }

    fn operation(success: bool, connection_id: u64) -> OperationResponse {
        OperationResponse {
            success,
            connection_id,
            ..Default::default()
        }
    }

    #[async_trait]
    impl SidecarService for Scripted {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let mut request = request.into_inner();
            let request_id = request.request_id;
            let (body, hang) = {
                let mut state = self.state.lock_recover();
                match request.body.take() {
                    Some(request::Body::Hello(hello)) => {
                        state.frames.push("hello");
                        state.hello_enumeration.push(hello.supports_enumeration);
                        let reply = HelloResponse {
                            version: PROTOCOL_VERSION,
                            implementation: "enumerate-test".to_owned(),
                            supports_enumeration: state.supports_enumeration,
                            supports_auth_material: true,
                            ..Default::default()
                        };
                        (Some(response::Body::Hello(reply)), None)
                    }
                    Some(request::Body::AllocEnv(_)) => {
                        state.frames.push("alloc_env");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::AllocConnect(_)) => {
                        state.frames.push("alloc_connect");
                        (Some(response::Body::Operation(operation(true, 7))), None)
                    }
                    Some(request::Body::Connect(connect)) => {
                        state.frames.push("connect");
                        state
                            .connection_strings
                            .push(connect.connection_string.clone());
                        state.connect_auths.push(connect.auth.clone());
                        match state.connect {
                            ConnectReply::Success => (
                                Some(response::Body::Operation(operation(
                                    true,
                                    connect.connection_id,
                                ))),
                                None,
                            ),
                            ConnectReply::Failure { sql_state, message } => (
                                Some(response::Body::Operation(OperationResponse {
                                    success: false,
                                    sql_state: sql_state.to_owned(),
                                    error_message: message.to_owned(),
                                    ..Default::default()
                                })),
                                None,
                            ),
                            ConnectReply::Hang(duration) => (
                                Some(response::Body::Operation(operation(
                                    true,
                                    connect.connection_id,
                                ))),
                                Some(duration),
                            ),
                        }
                    }
                    Some(request::Body::Enumerate(enumerate)) => {
                        state.frames.push("enumerate");
                        state.enumerations.push((
                            enumerate.connection_id,
                            enumerate.scope,
                            enumerate.max_items,
                        ));
                        match state.script.clone() {
                            Script::Reply(reply) => (Some(response::Body::Enumerate(reply)), None),
                            Script::WrongVariant => {
                                (Some(response::Body::Operation(operation(true, 0))), None)
                            }
                            Script::EmptyBody => (None, None),
                            Script::FrameError => {
                                return Err(Status::internal("frame error"));
                            }
                            Script::Hang(duration) => (
                                Some(response::Body::Enumerate(EnumerateResponse {
                                    supported: true,
                                    success: true,
                                    ..Default::default()
                                })),
                                Some(duration),
                            ),
                        }
                    }
                    Some(request::Body::Disconnect(_)) => {
                        state.frames.push("disconnect");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::FreeConnect(_)) => {
                        state.frames.push("free_connect");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    Some(request::Body::FreeEnv(_)) => {
                        state.frames.push("free_env");
                        (Some(response::Body::Operation(operation(true, 0))), None)
                    }
                    _ => (Some(response::Body::Operation(operation(true, 0))), None),
                }
            };
            if let Some(duration) = hang {
                std::thread::sleep(duration);
            }
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body,
            }))
        }
    }

    struct Fixture {
        config: DriverConfig,
        state: Arc<Mutex<State>>,
        _server: TestServer,
        _roots: TrustRootsGuard,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new(supports_enumeration: bool, connect: ConnectReply, script: Script) -> Self {
            let identity = TlsIdentity::generate();
            let state = Arc::new(Mutex::new(State {
                supports_enumeration,
                connect,
                script,
                frames: Vec::new(),
                hello_enumeration: Vec::new(),
                connection_strings: Vec::new(),
                connect_auths: Vec::new(),
                enumerations: Vec::new(),
            }));
            let server = TestServer::start_tls(
                Scripted {
                    state: Arc::clone(&state),
                },
                &identity,
                false,
            );
            let dir = tempfile::tempdir().expect("tempdir");
            let token = dir.path().join("token");
            std::fs::write(&token, b"enum-token\n").expect("write the token");
            let config = DriverConfig::test_grpc(
                server.endpoint(),
                GrpcAuthKeys {
                    server_name: Some("localhost".to_owned()),
                    token_file: Some(token),
                    ..Default::default()
                },
            );
            let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                .expect("install the test trust roots");
            Self {
                config,
                state,
                _server: server,
                _roots: roots,
                _dir: dir,
            }
        }

        fn frames(&self) -> Vec<&'static str> {
            self.state.lock_recover().frames.clone()
        }

        fn count(&self, frame: &str) -> usize {
            self.frames()
                .into_iter()
                .filter(|candidate| *candidate == frame)
                .count()
        }

        fn hello_enumeration(&self) -> Vec<bool> {
            self.state.lock_recover().hello_enumeration.clone()
        }

        fn enumerations(&self) -> Vec<(u64, i32, u32)> {
            self.state.lock_recover().enumerations.clone()
        }

        fn connection_strings(&self) -> Vec<String> {
            self.state.lock_recover().connection_strings.clone()
        }

        fn connect_auths(&self) -> Vec<Option<AuthMaterial>> {
            self.state.lock_recover().connect_auths.clone()
        }
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn success_names(names: &[&str]) -> Script {
        Script::Reply(EnumerateResponse {
            supported: true,
            success: true,
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            ..Default::default()
        })
    }

    fn sql_state(outcome: &EnumerateOutcome) -> Option<&str> {
        match outcome {
            EnumerateOutcome::Failed { sql_state, .. } => sql_state.as_deref(),
            _ => None,
        }
    }

    #[test]
    fn capability_absent_is_unsupported_without_a_request() {
        let fixture = Fixture::new(false, ConnectReply::Success, success_names(&["Sales"]));
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(outcome, EnumerateOutcome::Unsupported);
        assert_eq!(fixture.hello_enumeration(), vec![true]);
        assert_eq!(fixture.count("hello"), 1);
        assert_eq!(fixture.count("alloc_env"), 1);
        assert_eq!(fixture.count("alloc_connect"), 0);
        assert_eq!(fixture.count("connect"), 0);
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn databases_scope_returns_names_in_sidecar_order() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["Sales", "Warehouse"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
                truncated: false,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 0)]
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn schemas_scope_returns_names() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["dbo", "audit"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Schemas,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["dbo".to_owned(), "audit".to_owned()],
                truncated: false,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Schemas as i32, 0)]
        );
    }

    #[test]
    fn per_scope_unsupported_maps_to_unsupported() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: false,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(outcome, EnumerateOutcome::Unsupported);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn truncated_reply_reports_truncated() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: true,
                names: vec!["Sales".to_owned()],
                truncated: true,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned()],
                truncated: true,
            }
        );
    }

    #[test]
    fn max_items_zero_applies_the_host_default() {
        let many: Vec<String> = (0..(DEFAULT_MAX_ITEMS + 1))
            .map(|index| format!("db{index}"))
            .collect();
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: true,
                names: many,
                truncated: false,
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                max_items: 0,
                ..EnumerateLimits::default()
            },
        );

        match outcome {
            EnumerateOutcome::Enumerated { names, truncated } => {
                assert_eq!(names.len(), DEFAULT_MAX_ITEMS as usize);
                assert!(truncated, "the cap dropped names");
            }
            other => panic!("expected Enumerated, got {other:?}"),
        }
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 0)]
        );
    }

    #[test]
    fn max_items_caps_forwarded_and_returned_names() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["a", "b", "c", "d"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                max_items: 2,
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["a".to_owned(), "b".to_owned()],
                truncated: true,
            }
        );
        assert_eq!(
            fixture.enumerations(),
            vec![(7, WireScope::Databases as i32, 2)]
        );
    }

    #[test]
    fn duplicate_names_keep_the_first_occurrence() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            success_names(&["beta", "alpha", "beta", "gamma"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Enumerated {
                names: vec!["beta".to_owned(), "alpha".to_owned(), "gamma".to_owned()],
                truncated: false,
            }
        );
    }

    #[test]
    fn discovery_failure_maps_im002() {
        let outcome = enumerate_resolved(
            Err(ConfigError::NotFound {
                key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
            }),
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("IM002"));
    }

    #[test]
    fn unusable_configuration_maps_im001() {
        // A loopback endpoint with no client certificate and no token cannot be
        // used; the plan build is the connect path's stored `IM001`.
        let config = DriverConfig::test_grpc("https://127.0.0.1:1", GrpcAuthKeys::default());
        let outcome = enumerate(
            &config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("IM001"));
    }

    #[test]
    fn channel_failure_maps_08001() {
        let dir = tempfile::tempdir().expect("tempdir");
        let token = dir.path().join("token");
        std::fs::write(&token, b"enum-token\n").expect("write the token");
        // A valid plan pointing at a closed loopback port: the channel cannot
        // be established.
        let config = DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            GrpcAuthKeys {
                server_name: Some("localhost".to_owned()),
                token_file: Some(token),
                ..Default::default()
            },
        );
        let outcome = enumerate(
            &config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08001"));
    }

    #[test]
    fn transport_failure_maps_08s01() {
        let fixture = Fixture::new(true, ConnectReply::Success, Script::FrameError);
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08S01"));
    }

    #[test]
    fn connect_failure_maps_the_connect_sqlstate() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Failure {
                sql_state: "28000",
                message: "Login failed",
            },
            success_names(&["Sales"]),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Failed {
                sql_state: Some("28000".to_owned()),
                message: "Login failed".to_owned(),
            }
        );
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn reply_failure_maps_the_reply_sqlstate() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Reply(EnumerateResponse {
                supported: true,
                success: false,
                sql_state: "08004".to_owned(),
                error_message: "session limit".to_owned(),
                ..Default::default()
            }),
        );
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(
            outcome,
            EnumerateOutcome::Failed {
                sql_state: Some("08004".to_owned()),
                message: "session limit".to_owned(),
            }
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn malformed_reply_maps_08s01() {
        let fixture = Fixture::new(true, ConnectReply::Success, Script::EmptyBody);
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert_eq!(sql_state(&outcome), Some("08S01"));
    }

    #[test]
    fn unexpected_reply_maps_hy000() {
        // A well-formed reply with a different response variant.
        {
            let fixture = Fixture::new(true, ConnectReply::Success, Script::WrongVariant);
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
        // Contradictory: failure without a SQLSTATE.
        {
            let fixture = Fixture::new(
                true,
                ConnectReply::Success,
                Script::Reply(EnumerateResponse {
                    supported: true,
                    success: false,
                    ..Default::default()
                }),
            );
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
        // Contradictory: success carrying a SQLSTATE.
        {
            let fixture = Fixture::new(
                true,
                ConnectReply::Success,
                Script::Reply(EnumerateResponse {
                    supported: true,
                    success: true,
                    sql_state: "01000".to_owned(),
                    ..Default::default()
                }),
            );
            let outcome = enumerate(
                &fixture.config,
                &values(&[("Server", "db")]),
                EnumerateScope::Databases,
                EnumerateLimits::default(),
            );
            assert_eq!(sql_state(&outcome), Some("HY000"));
        }
    }

    #[test]
    fn deadline_maps_hyt00() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Success,
            Script::Hang(Duration::from_millis(500)),
        );
        let started = std::time::Instant::now();
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                deadline: Duration::from_millis(50),
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(sql_state(&outcome), Some("HYT00"));
        assert!(
            started.elapsed() < WAIT,
            "the probe outlived its deadline: {:?}",
            started.elapsed()
        );
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn probe_deadline_bounds_a_hung_connect_frame() {
        let fixture = Fixture::new(
            true,
            ConnectReply::Hang(Duration::from_millis(500)),
            success_names(&["Sales"]),
        );
        let started = std::time::Instant::now();
        let outcome = enumerate(
            &fixture.config,
            &values(&[("Server", "db")]),
            EnumerateScope::Databases,
            EnumerateLimits {
                deadline: Duration::from_millis(50),
                ..EnumerateLimits::default()
            },
        );

        assert_eq!(sql_state(&outcome), Some("HYT00"));
        assert!(
            started.elapsed() < WAIT,
            "the probe outlived its deadline: {:?}",
            started.elapsed()
        );
        assert_eq!(fixture.count("connect"), 1);
        assert_eq!(fixture.count("enumerate"), 0);
        assert_eq!(fixture.count("free_connect"), 1);
        assert_eq!(fixture.count("free_env"), 1);
    }

    #[test]
    fn values_are_forwarded_unchanged() {
        let fixture = Fixture::new(true, ConnectReply::Success, success_names(&["Sales"]));
        let values = values(&[("PWD", "p@ss;word"), ("Server", "db host"), ("UID", "user")]);
        let outcome = enumerate(
            &fixture.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );

        assert!(matches!(outcome, EnumerateOutcome::Enumerated { .. }));
        assert_eq!(
            fixture.connection_strings(),
            vec!["Server=db host;UID=user;".to_owned()]
        );
        let auths = fixture.connect_auths();
        assert_eq!(auths.len(), 1);
        match auths[0].as_ref().and_then(|auth| auth.kind.as_ref()) {
            Some(auth_material::Kind::Basic(basic)) => {
                assert_eq!(basic.user, "user");
                assert_eq!(basic.password, "p@ss;word");
            }
            other => panic!("expected Basic material, got {other:?}"),
        }
    }

    #[test]
    fn outcome_and_status_contain_no_value_or_secret() {
        let fixture = Fixture::new(true, ConnectReply::Success, success_names(&["Sales"]));
        let values = values(&[("PWD", "hunter2"), ("Server", "db"), ("UID", "user")]);
        let outcome = enumerate(
            &fixture.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );
        assert!(matches!(outcome, EnumerateOutcome::Enumerated { .. }));
        let rendered = format!("{outcome:?}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(!rendered.contains("enum-token"), "{rendered}");

        let failing = Fixture::new(
            true,
            ConnectReply::Failure {
                sql_state: "28000",
                message: "Login failed",
            },
            success_names(&["Sales"]),
        );
        let outcome = enumerate(
            &failing.config,
            &values,
            EnumerateScope::Databases,
            EnumerateLimits::default(),
        );
        assert_eq!(sql_state(&outcome), Some("28000"));
        let rendered = format!("{outcome:?}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(!rendered.contains("enum-token"), "{rendered}");
    }
}
