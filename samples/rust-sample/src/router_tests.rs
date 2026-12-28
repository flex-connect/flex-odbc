//! Routing tests for the sample's capability-split router.

use flex_odbc_proto::{
    AttributeScope, AuthConfigRequest, AuthMaterial, AuthMethod, CertificateAuth, CertificateStore,
    ConnectRequest, EndTranOperation, EndTranRequest, EnumerateRequest, EnumerateResponse,
    EnumerateScope, GetAttributeRequest, GetInfoRequest, GetTablesRequest, GetTypeInfoRequest,
    HelloRequest, IntegratedAuth, OAuth2Auth, RefreshAuthRequest, Request, SetAttributeRequest,
    StoreCertificate, auth_material, certificate_auth, request, response,
};
use flex_odbc_server::{CancelToken, ConnectionBackend, Router, SessionHandler, SessionReply};

use crate::test_support::{backend, router};

fn invoke(router: &mut Router, request_id: u64, body: request::Body) -> SessionReply {
    SessionHandler::call(
        router,
        Request {
            protocol_version: 1,
            request_id,
            body: Some(body),
        },
        CancelToken::default(),
    )
}

fn connected(router: &mut Router) -> u64 {
    let allocated = invoke(router, 10, request::Body::AllocConnect(Default::default()));
    let connection_id = match allocated.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(reply.success);
            reply.connection_id
        }
        _ => panic!("expected an alloc_connect operation reply, got another body"),
    };
    let connect = invoke(
        router,
        11,
        request::Body::Connect(ConnectRequest {
            connection_string: "DSN=mock".to_owned(),
            connection_id,
            auth: None,
        }),
    );
    match connect.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(reply.success, "{}", reply.error_message);
        }
        _ => panic!("expected a connect operation reply, got another body"),
    }
    connection_id
}

#[test]
fn hello_advertises_auth_refresh() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::Hello(hello)) => {
            assert!(hello.supports_auth_refresh);
            assert!(hello.supports_auth_material);
            assert!(hello.supports_auth_config);
            assert!(hello.supports_static_cursor);
            assert!(hello.supports_cancel);
        }
        _ => panic!("expected a hello reply, got another body"),
    }
}

#[test]
fn hello_declares_the_starter_gaps() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::Hello(hello)) => {
            assert_eq!(
                hello.unimplemented_functions,
                vec![
                    "SQLColumnPrivileges",
                    "SQLColumns",
                    "SQLForeignKeys",
                    "SQLGetConnectAttr",
                    "SQLGetStmtAttr",
                    "SQLPrimaryKeys",
                    "SQLProcedureColumns",
                    "SQLProcedures",
                    "SQLSetConnectAttr",
                    "SQLSetStmtAttr",
                    "SQLSpecialColumns",
                    "SQLStatistics",
                    "SQLTablePrivileges",
                    "SQLTables",
                ]
            );
            assert!(hello.supports_cancel);
            assert!(hello.supports_auth_material);
            assert!(hello.supports_auth_config);
            assert!(hello.supports_static_cursor);
            assert!(hello.supports_bookmarks);
            assert!(hello.supports_auth_refresh);
            assert!(hello.supports_output_parameters);
            assert!(hello.supports_integrated_auth);
            assert!(hello.supports_set_pos);
            assert!(hello.supports_bulk_operations);
        }
        _ => panic!("expected a hello reply, got another body"),
    }
}

#[test]
fn hello_advertises_supports_integrated_auth() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::Hello(hello)) => assert!(hello.supports_integrated_auth),
        _ => panic!("expected a hello reply, got another body"),
    }
}

#[test]
fn hello_advertises_supports_certificate_auth() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::Hello(hello)) => assert!(hello.supports_certificate_auth),
        _ => panic!("expected a hello reply, got another body"),
    }
}

#[test]
fn hello_omits_the_enumeration_capability() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::Hello(hello)) => assert!(!hello.supports_enumeration),
        _ => panic!("expected a hello reply, got another body"),
    }
}

#[test]
fn enumerate_request_answers_the_enumerate_not_supported_shape() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        31,
        request::Body::Enumerate(EnumerateRequest {
            connection_id: 1,
            scope: EnumerateScope::Schemas as i32,
            max_items: 0,
        }),
    );

    match routed.response.body {
        Some(response::Body::Enumerate(enumerate)) => {
            assert_eq!(
                enumerate,
                EnumerateResponse {
                    supported: false,
                    success: false,
                    sql_state: String::new(),
                    error_message: String::new(),
                    names: Vec::new(),
                    truncated: false,
                }
            );
        }
        _ => panic!("expected an enumerate reply, got another body"),
    }
}

#[test]
fn end_tran_request_is_refused_as_unsupported() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        32,
        request::Body::EndTran(EndTranRequest {
            connection_id: 1,
            operation: EndTranOperation::Commit as i32,
        }),
    );

    match routed.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "HYC00");
        }
        _ => panic!("expected an operation reply, got another body"),
    }
}

#[test]
fn auth_config_lists_certificate() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        2,
        request::Body::AuthConfig(AuthConfigRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::AuthConfig(reply)) => assert!(
            reply.methods.contains(&(AuthMethod::Certificate as i32)),
            "{:?}",
            reply.methods
        ),
        _ => panic!("expected an auth_config reply, got another body"),
    }
}

#[test]
fn accepts_the_certificate_marker() {
    let mut backend = backend();
    let connection_id = ConnectionBackend::alloc_connect(&mut backend).connection_id;
    let reply = ConnectionBackend::connect(
        &mut backend,
        ConnectRequest {
            connection_id,
            connection_string:
                "DSN=mock;CertificateThumbprint=0123456789abcdef0123456789abcdef01234567".to_owned(),
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Certificate(CertificateAuth {
                    source: Some(certificate_auth::Source::Store(StoreCertificate {
                        store: CertificateStore::CurrentUser as i32,
                        thumbprint: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    })),
                })),
            }),
        },
    );
    assert!(reply.success, "{}", reply.error_message);
    assert_eq!(backend.certificate_source(connection_id), Some("store"));
}

#[test]
fn auth_config_lists_integrated() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        2,
        request::Body::AuthConfig(AuthConfigRequest::default()),
    );

    match routed.response.body {
        Some(response::Body::AuthConfig(reply)) => assert!(
            reply.methods.contains(&(AuthMethod::Integrated as i32)),
            "{:?}",
            reply.methods
        ),
        _ => panic!("expected an auth_config reply, got another body"),
    }
}

#[test]
fn accepts_the_integrated_marker() {
    let mut backend = backend();
    let connection_id = ConnectionBackend::alloc_connect(&mut backend).connection_id;
    for allow_ui in [false, true] {
        let reply = ConnectionBackend::connect(
            &mut backend,
            ConnectRequest {
                connection_id,
                connection_string: "DSN=mock;Trusted_Connection=yes".to_owned(),
                auth: Some(AuthMaterial {
                    kind: Some(auth_material::Kind::Integrated(IntegratedAuth { allow_ui })),
                }),
            },
        );
        assert!(reply.success, "{}", reply.error_message);
        assert_eq!(backend.integrated_allow_ui(connection_id), Some(allow_ui));
    }
}

#[test]
fn rejects_an_unknown_auth_family() {
    let mut router = router();
    let connection_id = connected(&mut router);
    let routed = invoke(
        &mut router,
        4,
        request::Body::Connect(ConnectRequest {
            connection_id,
            connection_string: "DSN=mock".to_owned(),
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Bearer(flex_odbc_proto::BearerAuth {
                    token: "sentinel".to_owned(),
                })),
            }),
        }),
    );

    match routed.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "28000");
        }
        _ => panic!("expected an operation reply, got another body"),
    }
}

#[test]
fn refresh_auth_replies_with_its_own_body() {
    let mut router = router();
    let connection_id = connected(&mut router);

    let routed = invoke(
        &mut router,
        2,
        request::Body::RefreshAuth(RefreshAuthRequest {
            connection_id,
            auth: Some(OAuth2Auth {
                access_token: "refreshed".to_owned(),
                token_type: "Bearer".to_owned(),
                expires_at_unix_seconds: 0,
                scope: String::new(),
                issuer: String::new(),
            }),
        }),
    );

    match routed.response.body {
        Some(response::Body::RefreshAuth(reply)) => {
            assert!(reply.success);
            assert!(reply.sql_state.is_empty());
        }
        _ => panic!("expected a refresh_auth reply, got another body"),
    }
}

#[test]
fn router_keeps_the_08003_gate_for_catalog_attributes_and_info() {
    let mut router = router();

    let catalog = invoke(
        &mut router,
        1,
        request::Body::GetTables(GetTablesRequest {
            connection_id: 1,
            statement_id: 1,
            ..GetTablesRequest::default()
        }),
    );
    match catalog.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "08003");
        }
        _ => panic!("expected an operation reply, got another body"),
    }

    let set_statement = invoke(
        &mut router,
        2,
        request::Body::SetAttribute(SetAttributeRequest {
            scope: AttributeScope::Statement as i32,
            connection_id: 1,
            statement_id: 1,
            attribute: 5,
            value: None,
        }),
    );
    match set_statement.response.body {
        Some(response::Body::Attribute(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "08003");
        }
        _ => panic!("expected an attribute reply, got another body"),
    }

    let get_connection = invoke(
        &mut router,
        3,
        request::Body::GetAttribute(GetAttributeRequest {
            scope: AttributeScope::Connection as i32,
            connection_id: 1,
            statement_id: 0,
            attribute: 5,
        }),
    );
    match get_connection.response.body {
        Some(response::Body::Attribute(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "08003");
        }
        _ => panic!("expected an attribute reply, got another body"),
    }

    let info = invoke(
        &mut router,
        4,
        request::Body::GetInfo(GetInfoRequest {
            connection_id: 1,
            info_type: 17,
        }),
    );
    match info.response.body {
        Some(response::Body::GetInfo(reply)) => {
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "08003");
        }
        _ => panic!("expected a get_info reply, got another body"),
    }
}

#[test]
fn router_refuses_a_direct_cancel_call() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        40,
        request::Body::Cancel(flex_odbc_proto::CancelRequest {
            target_request_id: 77,
        }),
    );
    assert!(!routed.close);
    match routed.response.body {
        Some(response::Body::Cancel(reply)) => {
            assert_eq!(reply.target_request_id, 77);
            assert!(!reply.accepted);
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "HYC00");
            assert_eq!(
                reply.error_message,
                "the sidecar does not support cancellation"
            );
            assert!(reply.diagnostics.is_empty());
        }
        _ => panic!("expected a cancel reply, got another body"),
    }
}

#[test]
fn router_advertises_type_info_and_dispatches_it() {
    let mut router = router();
    let routed = invoke(
        &mut router,
        1,
        request::Body::Hello(HelloRequest::default()),
    );
    match routed.response.body {
        Some(response::Body::Hello(hello)) => assert!(hello.supports_type_info),
        _ => panic!("expected a hello reply, got another body"),
    }

    let connection_id = connected(&mut router);
    let type_info = invoke(
        &mut router,
        3,
        request::Body::GetTypeInfo(GetTypeInfoRequest {
            connection_id,
            statement_id: 1,
            data_type: 0,
            max_rows: 0,
            max_bytes: 0,
        }),
    );
    match type_info.response.body {
        Some(response::Body::Operation(reply)) => {
            assert!(reply.success, "{}", reply.error_message);
            let result = reply.result.expect("the type-info result metadata");
            assert_eq!(result.columns.len(), 19);
            assert!(reply.page.is_some());
        }
        _ => panic!("expected an operation reply, got another body"),
    }
}
