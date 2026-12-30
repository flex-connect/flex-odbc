//! Routing tests for the sample's capability-split router.

use flex_odbc_proto::{
    AttributeScope, AuthConfigRequest, AuthMaterial, AuthMethod, CertificateAuth, CertificateStore,
    ConnectRequest, EndTranOperation, EndTranRequest, EnumerateRequest, EnumerateResponse,
    EnumerateScope, ExecDirectRequest, FetchRequest, GetAttributeRequest, GetInfoRequest,
    GetTablesRequest, GetTypeInfoRequest, HelloRequest, IntegratedAuth, OAuth2Auth,
    OperationResponse, Page, RefreshAuthRequest, Request, Row, SetAttributeRequest,
    StoreCertificate, auth_material, certificate_auth, request, response,
};
use flex_odbc_server::{CancelToken, ConnectionBackend, Router, SessionHandler, SessionReply};
use prost::Message;

use crate::test_support::{backend, router};
use crate::{CUSTOMER_TYPES_SQL, LONGVARCHAR_20KB_SQL};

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

fn operation_response(
    router: &mut Router,
    request_id: u64,
    body: request::Body,
) -> OperationResponse {
    match invoke(router, request_id, body).response.body {
        Some(response::Body::Operation(reply)) => reply,
        _ => panic!("expected an operation reply, got another body"),
    }
}

fn exec_direct_page(
    router: &mut Router,
    request_id: u64,
    connection_id: u64,
    query: &str,
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let reply = operation_response(
        router,
        request_id,
        request::Body::ExecDirect(ExecDirectRequest {
            connection_id,
            statement_id: 1,
            query: query.to_owned(),
            max_rows,
            max_bytes,
            ..Default::default()
        }),
    );
    assert!(reply.success, "{}", reply.error_message);
    reply.page.expect("exec_direct carries a page")
}

fn exec_direct_static_page(
    router: &mut Router,
    request_id: u64,
    connection_id: u64,
    query: &str,
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let reply = operation_response(
        router,
        request_id,
        request::Body::ExecDirect(ExecDirectRequest {
            connection_id,
            statement_id: 1,
            query: query.to_owned(),
            max_rows,
            max_bytes,
            static_cursor: true,
            ..Default::default()
        }),
    );
    assert!(reply.success, "{}", reply.error_message);
    reply.page.expect("exec_direct carries a page")
}

fn fetch_page(
    router: &mut Router,
    request_id: u64,
    connection_id: u64,
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let reply = operation_response(
        router,
        request_id,
        request::Body::Fetch(FetchRequest {
            connection_id,
            statement_id: 1,
            max_rows,
            max_bytes,
            ..Default::default()
        }),
    );
    assert!(reply.success, "{}", reply.error_message);
    reply.page.expect("fetch carries a page")
}

fn fetch_bookmark_page(
    router: &mut Router,
    request_id: u64,
    connection_id: u64,
    max_rows: u32,
    max_bytes: u32,
    bookmark: u64,
    bookmark_offset: i64,
) -> Page {
    let reply = operation_response(
        router,
        request_id,
        request::Body::Fetch(FetchRequest {
            connection_id,
            statement_id: 1,
            max_rows,
            max_bytes,
            bookmark,
            bookmark_offset,
            ..Default::default()
        }),
    );
    assert!(reply.success, "{}", reply.error_message);
    reply.page.expect("fetch carries a page")
}

fn type_info_page(
    router: &mut Router,
    request_id: u64,
    connection_id: u64,
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let reply = operation_response(
        router,
        request_id,
        request::Body::GetTypeInfo(GetTypeInfoRequest {
            connection_id,
            statement_id: 1,
            data_type: 0,
            max_rows,
            max_bytes,
        }),
    );
    assert!(reply.success, "{}", reply.error_message);
    reply.page.expect("get_type_info carries a page")
}

fn page_len_with_rows(framing: &Page, rows: Vec<Row>) -> usize {
    Page {
        rows,
        has_more: framing.has_more,
        first_row: framing.first_row,
        row_count: framing.row_count,
    }
    .encoded_len()
}

fn collect_remaining_rows(
    router: &mut Router,
    first_request_id: u64,
    connection_id: u64,
    first: Page,
) -> Vec<Row> {
    let mut rows = first.rows;
    let mut has_more = first.has_more;
    let mut request_id = first_request_id;
    let mut pages = 0;
    while has_more {
        let next = fetch_page(router, request_id, connection_id, 0, 0);
        request_id += 1;
        rows.extend(next.rows);
        has_more = next.has_more;
        pages += 1;
        assert!(pages < 100, "fetch loop did not terminate");
    }
    rows
}

#[test]
fn exec_direct_respects_max_bytes_and_page_rows() {
    let mut session = router();
    let connection_id = connected(&mut session);

    let baseline = exec_direct_page(&mut session, 1, connection_id, CUSTOMER_TYPES_SQL, 0, 0);
    assert_eq!(baseline.rows.len(), 2);
    assert!(baseline.has_more);

    let one_row_len = page_len_with_rows(&baseline, vec![baseline.rows[0].clone()]);
    let full_page_len = page_len_with_rows(&baseline, baseline.rows.clone());
    assert!(one_row_len > 1);
    assert_eq!(full_page_len, baseline.encoded_len());
    assert!(full_page_len > one_row_len);

    let max_bytes = u32::try_from(one_row_len).expect("page length fits u32");
    let bounded = exec_direct_page(
        &mut session,
        2,
        connection_id,
        CUSTOMER_TYPES_SQL,
        0,
        max_bytes,
    );
    assert_eq!(bounded.rows.len(), 1);
    assert!(bounded.has_more);
    assert!(bounded.encoded_len() <= one_row_len);

    let under = u32::try_from(one_row_len - 1).expect("page length fits u32");
    let at_least_one =
        exec_direct_page(&mut session, 3, connection_id, CUSTOMER_TYPES_SQL, 0, under);
    assert_eq!(at_least_one.rows.len(), 1);
    assert!(at_least_one.has_more);

    let exact = u32::try_from(full_page_len).expect("page length fits u32");
    let both = exec_direct_page(&mut session, 4, connection_id, CUSTOMER_TYPES_SQL, 0, exact);
    assert_eq!(both.rows.len(), 2);
    assert!(both.has_more);
}

#[test]
fn exec_direct_byte_limit_splits_pages_without_loss() {
    let mut baseline_router = router();
    let baseline_connection = connected(&mut baseline_router);
    let baseline_first = exec_direct_page(
        &mut baseline_router,
        1,
        baseline_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    assert_eq!(baseline_first.rows.len(), 2);
    let full_rows = collect_remaining_rows(
        &mut baseline_router,
        2,
        baseline_connection,
        baseline_first.clone(),
    );
    assert_eq!(full_rows.len(), 6);

    let one_row_len = page_len_with_rows(&baseline_first, vec![baseline_first.rows[0].clone()]);
    let full_page_len = page_len_with_rows(&baseline_first, baseline_first.rows.clone());
    assert!(full_page_len > one_row_len);
    let max_bytes = u32::try_from(one_row_len).expect("page length fits u32");

    let mut split_router = router();
    let split_connection = connected(&mut split_router);
    let split = exec_direct_page(
        &mut split_router,
        1,
        split_connection,
        CUSTOMER_TYPES_SQL,
        0,
        max_bytes,
    );
    assert_eq!(split.rows.len(), 1);
    assert!(split.has_more);
    assert!(split.encoded_len() <= one_row_len);

    let collected = collect_remaining_rows(&mut split_router, 2, split_connection, split);
    assert_eq!(collected, full_rows);
}

#[test]
fn fetch_respects_max_bytes_and_continuation() {
    let mut baseline_router = router();
    let baseline_connection = connected(&mut baseline_router);
    let baseline_first = exec_direct_page(
        &mut baseline_router,
        1,
        baseline_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let full_rows =
        collect_remaining_rows(&mut baseline_router, 2, baseline_connection, baseline_first);
    assert_eq!(full_rows.len(), 6);

    let mut probe_router = router();
    let probe_connection = connected(&mut probe_router);
    let first_row = exec_direct_page(
        &mut probe_router,
        1,
        probe_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    assert_eq!(first_row.rows.len(), 1);
    let fetch_baseline = fetch_page(&mut probe_router, 2, probe_connection, 0, 0);
    assert_eq!(fetch_baseline.rows.len(), 2);
    assert!(fetch_baseline.has_more);
    let one_row_len = page_len_with_rows(&fetch_baseline, vec![fetch_baseline.rows[0].clone()]);
    let full_fetch_len = page_len_with_rows(&fetch_baseline, fetch_baseline.rows.clone());
    assert!(full_fetch_len > one_row_len);
    let max_bytes = u32::try_from(one_row_len).expect("page length fits u32");

    let mut bounded_router = router();
    let bounded_connection = connected(&mut bounded_router);
    let _ = exec_direct_page(
        &mut bounded_router,
        1,
        bounded_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    let bounded_fetch = fetch_page(&mut bounded_router, 2, bounded_connection, 0, max_bytes);
    assert_eq!(bounded_fetch.rows.len(), 1);
    assert!(bounded_fetch.has_more);
    assert!(bounded_fetch.encoded_len() <= one_row_len);

    let mut under_router = router();
    let under_connection = connected(&mut under_router);
    let _ = exec_direct_page(
        &mut under_router,
        1,
        under_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    let under = u32::try_from(one_row_len - 1).expect("page length fits u32");
    let at_least_one = fetch_page(&mut under_router, 2, under_connection, 0, under);
    assert_eq!(at_least_one.rows.len(), 1);
    assert!(at_least_one.has_more);

    let mut continuation_router = router();
    let continuation_connection = connected(&mut continuation_router);
    let exec = exec_direct_page(
        &mut continuation_router,
        1,
        continuation_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    assert_eq!(exec.rows.len(), 1);
    let split = fetch_page(
        &mut continuation_router,
        2,
        continuation_connection,
        0,
        max_bytes,
    );
    assert_eq!(split.rows.len(), 1);
    let mut collected = exec.rows;
    collected.extend(collect_remaining_rows(
        &mut continuation_router,
        3,
        continuation_connection,
        split,
    ));
    assert_eq!(collected, full_rows);
}

#[test]
fn get_type_info_respects_max_bytes() {
    let mut baseline_router = router();
    let baseline_connection = connected(&mut baseline_router);
    let baseline = type_info_page(&mut baseline_router, 1, baseline_connection, 0, 0);
    assert_eq!(baseline.rows.len(), 2);
    assert!(baseline.has_more);
    assert!(baseline.row_count > 2);
    let full_rows = collect_remaining_rows(
        &mut baseline_router,
        2,
        baseline_connection,
        baseline.clone(),
    );
    assert!(full_rows.len() > 2);

    let one_row_len = page_len_with_rows(&baseline, vec![baseline.rows[0].clone()]);
    let full_page_len = page_len_with_rows(&baseline, baseline.rows.clone());
    assert!(full_page_len > one_row_len);
    let max_bytes = u32::try_from(one_row_len).expect("page length fits u32");

    let mut session = router();
    let connection_id = connected(&mut session);
    let bounded = type_info_page(&mut session, 1, connection_id, 0, max_bytes);
    assert_eq!(bounded.rows.len(), 1);
    assert!(bounded.has_more);
    assert!(bounded.encoded_len() <= one_row_len);
    assert_eq!(bounded.first_row, baseline.first_row);
    assert_eq!(bounded.row_count, baseline.row_count);

    let under = u32::try_from(one_row_len - 1).expect("page length fits u32");
    let at_least_one = type_info_page(&mut session, 2, connection_id, 0, under);
    assert_eq!(at_least_one.rows.len(), 1);
    assert!(at_least_one.has_more);

    let mut split_router = router();
    let split_connection = connected(&mut split_router);
    let split = type_info_page(&mut split_router, 1, split_connection, 0, max_bytes);
    assert_eq!(split.rows.len(), 1);
    let collected = collect_remaining_rows(&mut split_router, 2, split_connection, split);
    assert_eq!(collected, full_rows);
}

#[test]
#[allow(clippy::too_many_lines)]
fn static_cursor_and_bookmark_fetch_respect_max_bytes() {
    let mut session = router();
    let connection_id = connected(&mut session);
    let baseline =
        exec_direct_static_page(&mut session, 1, connection_id, CUSTOMER_TYPES_SQL, 0, 0);
    assert_eq!(baseline.rows.len(), 2);
    assert!(baseline.has_more);
    assert_eq!(baseline.first_row, 1);
    assert_eq!(baseline.row_count, 6);
    assert_eq!(
        baseline
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );

    // A forward fetch on a static cursor keeps the snapshot framing and
    // bookmarks, starting at the next absolute row.
    let mut probe_router = router();
    let probe_connection = connected(&mut probe_router);
    let exec_one = exec_direct_static_page(
        &mut probe_router,
        1,
        probe_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    assert_eq!(exec_one.rows.len(), 1);
    assert_eq!(exec_one.first_row, 1);
    assert_eq!(exec_one.row_count, 6);
    assert_eq!(exec_one.rows[0].bookmark, 1);
    let fetch_baseline = fetch_page(&mut probe_router, 2, probe_connection, 0, 0);
    assert_eq!(fetch_baseline.rows.len(), 2);
    assert!(fetch_baseline.has_more);
    assert_eq!(fetch_baseline.first_row, 2);
    assert_eq!(fetch_baseline.row_count, 6);
    assert_eq!(
        fetch_baseline
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    let one_row_len = page_len_with_rows(&fetch_baseline, vec![fetch_baseline.rows[0].clone()]);
    let full_page_len = page_len_with_rows(&fetch_baseline, fetch_baseline.rows.clone());
    assert!(full_page_len > one_row_len);
    let max_bytes = u32::try_from(one_row_len).expect("page length fits u32");

    let mut bounded_router = router();
    let bounded_connection = connected(&mut bounded_router);
    let _ = exec_direct_static_page(
        &mut bounded_router,
        1,
        bounded_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    let bounded = fetch_page(&mut bounded_router, 2, bounded_connection, 0, max_bytes);
    assert_eq!(bounded.rows.len(), 1);
    assert!(bounded.has_more);
    assert_eq!(bounded.first_row, 2);
    assert_eq!(bounded.row_count, 6);
    assert_eq!(bounded.rows[0].bookmark, 2);
    assert!(bounded.encoded_len() <= one_row_len);
    let collected = collect_remaining_rows(&mut bounded_router, 3, bounded_connection, bounded);
    assert_eq!(
        collected.iter().map(|row| row.bookmark).collect::<Vec<_>>(),
        vec![2, 3, 4, 5, 6]
    );

    let mut under_router = router();
    let under_connection = connected(&mut under_router);
    let _ = exec_direct_static_page(
        &mut under_router,
        1,
        under_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    let under = u32::try_from(one_row_len - 1).expect("page length fits u32");
    let at_least_one = fetch_page(&mut under_router, 2, under_connection, 0, under);
    assert_eq!(at_least_one.rows.len(), 1);
    assert!(at_least_one.has_more);
    assert_eq!(at_least_one.first_row, 2);
    assert_eq!(at_least_one.row_count, 6);
    assert_eq!(at_least_one.rows[0].bookmark, 2);

    let mut multi_router = router();
    let multi_connection = connected(&mut multi_router);
    let _ = exec_direct_static_page(
        &mut multi_router,
        1,
        multi_connection,
        CUSTOMER_TYPES_SQL,
        1,
        0,
    );
    let full = u32::try_from(full_page_len).expect("page length fits u32");
    let multi = fetch_page(&mut multi_router, 2, multi_connection, 0, full);
    assert_eq!(multi.rows.len(), 2);
    assert!(multi.has_more);
    assert_eq!(multi.first_row, 2);
    assert_eq!(multi.row_count, 6);
    assert_eq!(
        multi
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert!(multi.encoded_len() <= full_page_len);

    // A bookmark fetch honours the same framing, bookmarks, and byte bound.
    let mut bookmark_router = router();
    let bookmark_connection = connected(&mut bookmark_router);
    let _ = exec_direct_static_page(
        &mut bookmark_router,
        1,
        bookmark_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let bookmark_baseline =
        fetch_bookmark_page(&mut bookmark_router, 2, bookmark_connection, 0, 0, 2, 0);
    assert_eq!(bookmark_baseline.rows.len(), 2);
    assert!(bookmark_baseline.has_more);
    assert_eq!(bookmark_baseline.first_row, 2);
    assert_eq!(bookmark_baseline.row_count, 6);
    assert_eq!(
        bookmark_baseline
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    let bookmark_one_row_len =
        page_len_with_rows(&bookmark_baseline, vec![bookmark_baseline.rows[0].clone()]);
    let bookmark_full_len = page_len_with_rows(&bookmark_baseline, bookmark_baseline.rows.clone());
    assert!(bookmark_full_len > bookmark_one_row_len);
    let bookmark_max = u32::try_from(bookmark_one_row_len).expect("page length fits u32");

    let mut bookmark_bounded_router = router();
    let bookmark_bounded_connection = connected(&mut bookmark_bounded_router);
    let _ = exec_direct_static_page(
        &mut bookmark_bounded_router,
        1,
        bookmark_bounded_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let bookmark_bounded = fetch_bookmark_page(
        &mut bookmark_bounded_router,
        2,
        bookmark_bounded_connection,
        0,
        bookmark_max,
        2,
        0,
    );
    assert_eq!(bookmark_bounded.rows.len(), 1);
    assert!(bookmark_bounded.has_more);
    assert_eq!(bookmark_bounded.first_row, 2);
    assert_eq!(bookmark_bounded.row_count, 6);
    assert_eq!(bookmark_bounded.rows[0].bookmark, 2);
    assert!(bookmark_bounded.encoded_len() <= bookmark_one_row_len);

    let mut bookmark_under_router = router();
    let bookmark_under_connection = connected(&mut bookmark_under_router);
    let _ = exec_direct_static_page(
        &mut bookmark_under_router,
        1,
        bookmark_under_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let bookmark_under = u32::try_from(bookmark_one_row_len - 1).expect("page length fits u32");
    let bookmark_at_least_one = fetch_bookmark_page(
        &mut bookmark_under_router,
        2,
        bookmark_under_connection,
        0,
        bookmark_under,
        2,
        0,
    );
    assert_eq!(bookmark_at_least_one.rows.len(), 1);
    assert!(bookmark_at_least_one.has_more);
    assert_eq!(bookmark_at_least_one.first_row, 2);
    assert_eq!(bookmark_at_least_one.row_count, 6);
    assert_eq!(bookmark_at_least_one.rows[0].bookmark, 2);

    let mut bookmark_multi_router = router();
    let bookmark_multi_connection = connected(&mut bookmark_multi_router);
    let _ = exec_direct_static_page(
        &mut bookmark_multi_router,
        1,
        bookmark_multi_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let bookmark_full = u32::try_from(bookmark_full_len).expect("page length fits u32");
    let bookmark_multi = fetch_bookmark_page(
        &mut bookmark_multi_router,
        2,
        bookmark_multi_connection,
        0,
        bookmark_full,
        2,
        0,
    );
    assert_eq!(bookmark_multi.rows.len(), 2);
    assert!(bookmark_multi.has_more);
    assert_eq!(bookmark_multi.first_row, 2);
    assert_eq!(bookmark_multi.row_count, 6);
    assert_eq!(
        bookmark_multi
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert!(bookmark_multi.encoded_len() <= bookmark_full_len);

    // A bookmark offset resolves the same absolute row.
    let mut offset_router = router();
    let offset_connection = connected(&mut offset_router);
    let _ = exec_direct_static_page(
        &mut offset_router,
        1,
        offset_connection,
        CUSTOMER_TYPES_SQL,
        0,
        0,
    );
    let offset = fetch_bookmark_page(&mut offset_router, 2, offset_connection, 0, 0, 1, 1);
    assert_eq!(offset.first_row, 2);
    assert_eq!(offset.row_count, 6);
    assert_eq!(
        offset
            .rows
            .iter()
            .map(|row| row.bookmark)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
}

#[test]
fn longvarchar_row_larger_than_max_bytes_is_a_one_row_page() {
    let mut session = router();
    let connection_id = connected(&mut session);
    let page = exec_direct_page(&mut session, 1, connection_id, LONGVARCHAR_20KB_SQL, 0, 16);
    assert_eq!(page.rows.len(), 1);
    assert!(!page.has_more);
    assert!(page.encoded_len() > 16);
    let cell = page.rows[0].cells[0].clone();
    let value = cell.value.expect("text value");
    match value.kind {
        Some(flex_odbc_proto::value::Kind::Text(text)) => assert_eq!(text.len(), 20_000),
        other => panic!("expected text value, got {other:?}"),
    }
}
