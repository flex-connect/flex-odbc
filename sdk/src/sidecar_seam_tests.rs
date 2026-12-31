#[cfg(test)]
mod inner {
    use super::super::test_support::{FakeSidecarClient, FakeSidecarConnector};
    use super::super::*;

    use flex_odbc_proto::{
        GetInfoResponse, GetInfoValue, HelloResponse, OperationResponse, get_info_response,
        get_info_value,
    };

    use crate::odbc::handles::{self, EnvReady, Environment};
    use crate::odbc::info::{InfoValue, get_info};
    use crate::odbc::{
        SQL_DBMS_NAME, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
        SQL_INVALID_HANDLE, SQL_NTS, SQL_SUCCESS,
    };
    use crate::session::CallDeadline;
    use crate::transport::GrpcClientPlan;

    fn plan() -> GrpcClientPlan {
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
            pin: None,
            launch: None,
        }
    }

    fn hello_ok() -> response::Body {
        response::Body::Hello(HelloResponse {
            version: PROTOCOL_VERSION,
            ..Default::default()
        })
    }

    fn operation_ok() -> response::Body {
        response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        })
    }

    #[test]
    fn fake_client_drives_domain_requests_without_a_transport() {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(hello_ok());
        client.push_reply(operation_ok());
        client.push_reply(response::Body::GetInfo(GetInfoResponse {
            success: true,
            value: Some(get_info_response::Value::Text("FakeDB".to_owned())),
            ..Default::default()
        }));
        client.push_reply(operation_ok());
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.mark_connected();
        assert_eq!(
            get_info(&dbc, SQL_DBMS_NAME).expect("info"),
            InfoValue::Text("FakeDB".to_owned())
        );
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt_handle = handles::to_handle(stmt_id.get());
        let mut query = *b"SELECT 1\0";
        // SAFETY: the statement handle is live and the query is NUL-terminated.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLPrepare(stmt_handle, query.as_mut_ptr(), i32::from(SQL_NTS))
            },
            SQL_SUCCESS
        );
        let bodies: Vec<&str> = client
            .requests()
            .iter()
            .map(|(_, body)| match body {
                request::Body::Hello(_) => "hello",
                request::Body::AllocEnv(_) => "alloc_env",
                request::Body::GetInfo(_) => "get_info",
                request::Body::Prepare(_) => "prepare",
                _ => "other",
            })
            .collect();
        assert_eq!(bodies, ["hello", "alloc_env", "get_info", "prepare"]);
        // SAFETY: the handles are live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_STMT, stmt_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        handles::free_environment_object(&env);
    }

    #[test]
    fn fake_connector_records_establishment_plans() {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(hello_ok());
        client.push_reply(operation_ok());
        client.push_reply(hello_ok());
        client.push_reply(operation_ok());
        let connector = Arc::new(FakeSidecarConnector::new(client));
        let dyn_connector: Arc<dyn SidecarConnector> = connector.clone();
        let env = Environment::with_connector(dyn_connector.clone());
        let expected = plan();
        assert_eq!(
            env.establish_with_plan(expected.clone())
                .expect("establish"),
            EnvReady::Connected
        );
        assert_eq!(connector.plans().len(), 1);
        assert_eq!(connector.plans()[0].port, expected.port);
        assert_eq!(connector.plans()[0].uri_host, expected.uri_host);

        let env_id = handles::alloc_env_with_connector(dyn_connector);
        let env2 = handles::env_object(env_id).expect("env");
        assert_eq!(
            env2.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        assert_eq!(connector.plans().len(), 2);
        handles::free_environment_object(&env2);
    }

    #[test]
    fn run_handshake_against_a_fake_client() {
        let client = FakeSidecarClient::new();
        client.push_reply(response::Body::Hello(HelloResponse {
            version: PROTOCOL_VERSION,
            supports_cancel: true,
            ..Default::default()
        }));
        client.push_reply(operation_ok());
        let next = run_handshake(&client, 10, CallDeadline::after(Duration::from_secs(1)))
            .expect("handshake");
        assert_eq!(next, 12);
        let requests = client.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].0, 10);
        assert!(matches!(requests[0].1, request::Body::Hello(_)));
        assert_eq!(requests[1].0, 11);
        assert!(matches!(requests[1].1, request::Body::AllocEnv(_)));
        assert!(client.capabilities().supports_cancel);
    }

    #[test]
    fn sidecar_client_and_connector_are_object_safe() {
        let client: Arc<dyn SidecarClient> = Arc::new(FakeSidecarClient::new());
        assert_eq!(client.capabilities(), SidecarCapabilities::default());
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(Arc::clone(&client)));
        let connected = connector.connect(&plan()).expect("connect");
        assert!(Arc::ptr_eq(&client, &connected));
    }

    #[test]
    fn explicit_parent_resolution_skips_the_registry() {
        let (env_id, env) = handles::alloc_env_object();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let desc_id = handles::alloc_desc(dbc_id).expect("desc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc object");
        let stmt = handles::get_stmt(stmt_id).expect("stmt object");
        let desc = handles::get_desc(desc_id).expect("desc object");
        assert!(Arc::ptr_eq(dbc.env(), &env));
        assert!(Arc::ptr_eq(stmt.connection(), &dbc));
        assert_eq!(desc.parent().connection(), Some(dbc_id));
        assert_eq!(stmt.ird().parent().statement(), Some(stmt_id));
        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        handles::free_environment_object(&env);
    }

    #[test]
    fn stale_handle_is_invalid_handle() {
        let (env_id, env) = handles::alloc_env_object();
        let handle = handles::to_handle(env_id.get());
        handles::free_environment_object(&env);
        // SAFETY: a freed handle is an opaque token and never dereferenced.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, handle) },
            SQL_INVALID_HANDLE
        );
        let bogus = handles::to_handle(0xdead_beef);
        // SAFETY: null output buffers are allowed on an invalid handle.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLGetDiagRec(
                    SQL_HANDLE_ENV,
                    bogus,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_INVALID_HANDLE
        );
    }

    #[test]
    fn parent_with_live_children_is_hy010() {
        let (env_id, env) = handles::alloc_env_object();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let env_handle = handles::to_handle(env_id.get());
        let dbc_handle = handles::to_handle(dbc_id.get());
        // SAFETY: both handles are live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_ERROR
        );
        assert_eq!(env.diags().records()[0].state_str(), "HY010");
        // SAFETY: the handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_ERROR
        );
        let dbc = handles::get_dbc(dbc_id).expect("dbc object");
        assert_eq!(dbc.diags().records()[0].state_str(), "HY010");
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        handles::free_environment_object(&env);
    }

    #[test]
    fn sql_disconnect_invalidates_statement_and_descriptor_handles() {
        let (env_id, env) = handles::alloc_env_object();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc_id).expect("dbc").mark_connected();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let desc_id = handles::alloc_desc(dbc_id).expect("desc");
        let dbc_handle = handles::to_handle(dbc_id.get());
        // SAFETY: the connection handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLDisconnect(dbc_handle) },
            SQL_SUCCESS
        );
        for (handle_type, handle) in [
            (SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            (SQL_HANDLE_DESC, handles::to_handle(desc_id.get())),
        ] {
            // SAFETY: the freed handles are opaque tokens.
            assert_eq!(
                unsafe {
                    crate::odbc::ffi::SQLGetDiagRec(
                        handle_type,
                        handle,
                        1,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                    )
                },
                SQL_INVALID_HANDLE
            );
        }
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        handles::free_environment_object(&env);
    }

    #[test]
    fn weak_child_upgrade_observes_concurrent_free() {
        let (env_id, env) = handles::alloc_env_object();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let weak = handles::lock(env.connections())
            .get(&dbc_id.get())
            .cloned()
            .expect("weak entry");
        assert!(weak.upgrade().is_some());
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert!(weak.upgrade().is_none(), "free drops the last strong ref");

        let held_id = handles::alloc_dbc(env_id, handles::WireConnId::new(2)).expect("dbc");
        let held = handles::get_dbc(held_id).expect("dbc object");
        let held_weak = handles::lock(env.connections())
            .get(&held_id.get())
            .cloned()
            .expect("weak entry");
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(held_id.get())),
            SQL_SUCCESS
        );
        let upgraded = held_weak.upgrade().expect("caller Arc keeps it alive");
        assert!(!handles::is_live(upgraded.handle().get()));
        drop(held);
        drop(upgraded);
        assert!(held_weak.upgrade().is_none());
        handles::free_environment_object(&env);
    }

    #[test]
    fn set_cursor_name_duplicate_check_uses_sibling_weak() {
        let env_id = handles::alloc_env();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let first_id = handles::alloc_stmt(dbc_id).expect("first");
        let second_id = handles::alloc_stmt(dbc_id).expect("second");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let first = handles::get_stmt(first_id).expect("first object");
        let second = handles::get_stmt(second_id).expect("second object");
        assert_eq!(
            first.set_cursor_name(&dbc, first_id.get(), "taken"),
            SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&dbc, second_id.get(), "taken"),
            SQL_ERROR
        );
        assert_eq!(second.diags().records()[0].state_str(), "3C000");
        drop(first);
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(first_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&dbc, second_id.get(), "taken"),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(second_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        let env = handles::get_env(env_id).expect("env");
        handles::free_environment_object(&env);
    }

    #[test]
    fn free_child_removes_parent_token_before_registry_drop() {
        let (env_id, env) = handles::alloc_env_object();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        assert!(handles::lock(env.connections()).contains_key(&dbc_id.get()));
        let dbc = handles::get_dbc(dbc_id).expect("dbc object");
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        assert!(handles::lock(dbc.statements()).contains_key(&stmt_id.get()));
        let desc_id = handles::alloc_desc(dbc_id).expect("desc");
        assert!(handles::lock(dbc.descriptors()).contains(&desc_id.get()));
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert!(!handles::lock(dbc.statements()).contains_key(&stmt_id.get()));
        assert!(!handles::is_live(stmt_id.get()));
        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc_id.get())),
            SQL_SUCCESS
        );
        assert!(!handles::lock(dbc.descriptors()).contains(&desc_id.get()));
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert!(!handles::lock(env.connections()).contains_key(&dbc_id.get()));
        handles::free_environment_object(&env);
    }

    #[test]
    fn fake_client_records_shutdown_and_cancel_outcome() {
        let client = FakeSidecarClient::new();
        client.set_cancel_outcome(CancelOutcome::Accepted);
        assert_eq!(
            client.cancel(1, CancelTarget::Connection(1)),
            CancelOutcome::Accepted
        );
        client.set_cancel_outcome(CancelOutcome::Unsupported);
        assert_eq!(
            client.cancel(
                2,
                CancelTarget::Statement {
                    connection_id: 1,
                    statement_id: 2,
                }
            ),
            CancelOutcome::Unsupported
        );
        assert_eq!(client.shutdown_count(), 0);
        assert!(!client.session_is_dead());
        client.shutdown();
        assert_eq!(client.shutdown_count(), 1);
        assert!(client.session_is_dead());
    }

    #[test]
    fn fake_client_configures_capabilities_and_info_values() {
        let client = FakeSidecarClient::new();
        let capabilities = SidecarCapabilities {
            supports_cancel: true,
            supports_static_cursor: true,
            ..Default::default()
        };
        client.install_capabilities(capabilities.clone());
        assert_eq!(client.capabilities(), capabilities);
        let values = vec![GetInfoValue {
            info_type: u32::from(SQL_DBMS_NAME),
            value: Some(get_info_value::Value::Text("FakeDB".to_owned())),
        }];
        client.install_get_info_values(values.clone());
        assert_eq!(client.get_info_values(), values);
        let auth = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: true,
            ..Default::default()
        };
        client.set_auth_capabilities(auth);
        assert_eq!(client.auth_capabilities(), auth);
    }
}
