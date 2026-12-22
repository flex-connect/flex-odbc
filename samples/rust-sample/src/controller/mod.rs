//! Request routing and per-domain handlers. The router owns envelope-level
//! decisions (version, missing body, close), and the handlers delegate each
//! operation to the backend.

mod connection_handler;
mod environment_handler;
mod statement_handler;

use flex_odbc_proto::{AttributeScope, Request, Response, request, response};

use crate::PROTOCOL_VERSION;
use crate::backend::Backend;
use crate::model::{
    CancelFlag, ColumnFilters, ColumnPrivilegeFilters, ForeignKeyFilters, PrimaryKeyFilters,
    ProcedureColumnFilters, ProceduresFilters, SpecialColumnFilters, StatisticsFilters,
    TableFilters, TablePrivilegeFilters,
};
use crate::view::ResponseFactory;

use connection_handler::ConnectionHandler;
use environment_handler::EnvironmentHandler;
use statement_handler::StatementHandler;

/// A routed response and whether the server should stop serving.
#[derive(Debug)]
pub struct RoutingResult {
    pub response: Response,
    pub close: bool,
}

/// Routes one request envelope to the backend.
pub struct RequestRouter;

impl RequestRouter {
    /// Route one envelope, installing the call's cancellation check on the
    /// backend so a scanning operation can stop early.
    #[allow(clippy::too_many_lines)]
    pub fn route<B: Backend>(
        request: Request,
        backend: &mut B,
        cancel: CancelFlag,
    ) -> RoutingResult {
        backend.set_cancel(cancel);
        let request_id = request.request_id;

        if request.protocol_version != PROTOCOL_VERSION {
            return RoutingResult {
                response: ResponseFactory::response(
                    request_id,
                    response::Body::Operation(ResponseFactory::failure(
                        "08001",
                        "unsupported protocol version",
                    )),
                ),
                close: true,
            };
        }

        let Some(body) = request.body else {
            return RoutingResult {
                response: ResponseFactory::response(
                    request_id,
                    response::Body::Operation(ResponseFactory::failure(
                        "08001",
                        "request had no body",
                    )),
                ),
                close: true,
            };
        };

        let mut close = false;
        let operation = match body {
            request::Body::Hello(_) => {
                return RoutingResult {
                    response: ResponseFactory::response(
                        request_id,
                        response::Body::Hello(ResponseFactory::hello("rust-sidecar")),
                    ),
                    close: false,
                };
            }
            request::Body::AllocEnv(_) => EnvironmentHandler::alloc_env(backend),
            request::Body::FreeEnv(_) => {
                close = true;
                EnvironmentHandler::free_env(backend)
            }
            request::Body::SetEnvAttr(attribute) => {
                EnvironmentHandler::set_env_attr(backend, attribute.attribute, attribute.value)
            }
            request::Body::AllocConnect(_) => ConnectionHandler::alloc_connect(backend),
            request::Body::AuthConfig(_) => {
                return RoutingResult {
                    response: ResponseFactory::auth_config_response(
                        request_id,
                        ResponseFactory::auth_config(),
                    ),
                    close: false,
                };
            }
            request::Body::RefreshAuth(refresh) => {
                return RoutingResult {
                    response: ResponseFactory::refresh_auth_response(
                        request_id,
                        ConnectionHandler::refresh_auth(
                            backend,
                            refresh.connection_id,
                            refresh.auth.as_ref(),
                        ),
                    ),
                    close: false,
                };
            }
            request::Body::Connect(connect) => ConnectionHandler::connect(
                backend,
                connect.connection_id,
                &connect.connection_string,
                connect.auth.as_ref(),
            ),
            request::Body::Disconnect(disconnect) => {
                ConnectionHandler::disconnect(backend, disconnect.connection_id)
            }
            request::Body::FreeConnect(free) => {
                ConnectionHandler::free_connect(backend, free.connection_id)
            }
            request::Body::GetInfo(get_info) => {
                return RoutingResult {
                    response: ResponseFactory::info_response(
                        request_id,
                        ConnectionHandler::get_info(
                            backend,
                            get_info.connection_id,
                            get_info.info_type,
                        ),
                    ),
                    close: false,
                };
            }
            request::Body::ExecDirect(exec) => StatementHandler::exec_direct(
                backend,
                exec.connection_id,
                exec.statement_id,
                &exec.query,
                &exec.parameters,
                exec.max_rows,
                exec.static_cursor,
                exec.row_limit,
            ),
            request::Body::Fetch(fetch) => StatementHandler::fetch(
                backend,
                fetch.connection_id,
                fetch.statement_id,
                fetch.max_rows,
                fetch.start_row,
                fetch.bookmark,
                fetch.bookmark_offset,
            ),
            request::Body::SetPos(set) => {
                StatementHandler::set_pos(backend, set.connection_id, set.statement_id, &set)
            }
            request::Body::MoreResults(more) => StatementHandler::more_results(
                backend,
                more.connection_id,
                more.statement_id,
                more.max_rows,
            ),
            // The sample does not implement schema enumeration (ADR 0019).
            request::Body::Enumerate(_) => {
                ResponseFactory::failure("HYC00", "enumeration is not supported")
            }
            // The CSV backend does not implement transaction control (ADR 0036).
            request::Body::EndTran(_) => {
                ResponseFactory::failure("HYC00", "transactions are not supported")
            }
            request::Body::Prepare(prepare) => StatementHandler::prepare(
                backend,
                prepare.connection_id,
                prepare.statement_id,
                &prepare.query,
            ),
            request::Body::Execute(execute) => StatementHandler::execute(
                backend,
                execute.connection_id,
                execute.statement_id,
                &execute.parameters,
                execute.max_rows,
                execute.static_cursor,
                execute.row_limit,
            ),
            request::Body::GetTypeInfo(type_info) => StatementHandler::get_type_info(
                backend,
                type_info.connection_id,
                type_info.statement_id,
                type_info.data_type,
                type_info.max_rows,
            ),
            request::Body::GetTables(tables) => StatementHandler::get_tables(
                backend,
                tables.connection_id,
                tables.statement_id,
                &TableFilters {
                    catalog: tables.catalog,
                    schema: tables.schema,
                    table: tables.table,
                    table_type: tables.table_type,
                },
                tables.max_rows,
            ),
            request::Body::GetColumns(columns) => StatementHandler::get_columns(
                backend,
                columns.connection_id,
                columns.statement_id,
                &ColumnFilters {
                    catalog: columns.catalog,
                    schema: columns.schema,
                    table: columns.table,
                    column: columns.column,
                },
                columns.max_rows,
            ),
            request::Body::GetPrimaryKeys(keys) => StatementHandler::get_primary_keys(
                backend,
                keys.connection_id,
                keys.statement_id,
                &PrimaryKeyFilters {
                    catalog: keys.catalog,
                    schema: keys.schema,
                    table: keys.table,
                },
                keys.max_rows,
            ),
            request::Body::GetStatistics(statistics) => StatementHandler::get_statistics(
                backend,
                statistics.connection_id,
                statistics.statement_id,
                &StatisticsFilters {
                    catalog: statistics.catalog,
                    schema: statistics.schema,
                    table: statistics.table,
                    unique: u16::try_from(statistics.unique).unwrap_or(u16::MAX),
                    reserved: u16::try_from(statistics.reserved_option).unwrap_or(u16::MAX),
                },
                statistics.max_rows,
            ),
            request::Body::GetSpecialColumns(columns) => StatementHandler::get_special_columns(
                backend,
                columns.connection_id,
                columns.statement_id,
                &SpecialColumnFilters {
                    catalog: columns.catalog,
                    schema: columns.schema,
                    table: columns.table,
                    identifier_type: u16::try_from(columns.identifier_type).unwrap_or(u16::MAX),
                    scope: u16::try_from(columns.scope).unwrap_or(u16::MAX),
                    nullable: u16::try_from(columns.nullable).unwrap_or(u16::MAX),
                },
                columns.max_rows,
            ),
            request::Body::GetProcedures(procedures) => StatementHandler::get_procedures(
                backend,
                procedures.connection_id,
                procedures.statement_id,
                &ProceduresFilters {
                    catalog: procedures.catalog,
                    schema: procedures.schema,
                    proc: procedures.proc,
                },
                procedures.max_rows,
            ),
            request::Body::GetProcedureColumns(columns) => StatementHandler::get_procedure_columns(
                backend,
                columns.connection_id,
                columns.statement_id,
                &ProcedureColumnFilters {
                    catalog: columns.catalog,
                    schema: columns.schema,
                    proc: columns.proc,
                    column: columns.column,
                },
                columns.max_rows,
            ),
            request::Body::GetTablePrivileges(privileges) => {
                StatementHandler::get_table_privileges(
                    backend,
                    privileges.connection_id,
                    privileges.statement_id,
                    &TablePrivilegeFilters {
                        catalog: privileges.catalog,
                        schema: privileges.schema,
                        table: privileges.table,
                    },
                    privileges.max_rows,
                )
            }
            request::Body::GetColumnPrivileges(privileges) => {
                StatementHandler::get_column_privileges(
                    backend,
                    privileges.connection_id,
                    privileges.statement_id,
                    &ColumnPrivilegeFilters {
                        catalog: privileges.catalog,
                        schema: privileges.schema,
                        table: privileges.table.unwrap_or_default(),
                        column: privileges.column,
                    },
                    privileges.max_rows,
                )
            }
            request::Body::GetForeignKeys(keys) => StatementHandler::get_foreign_keys(
                backend,
                keys.connection_id,
                keys.statement_id,
                &ForeignKeyFilters {
                    pk_catalog: keys.pk_catalog,
                    pk_schema: keys.pk_schema,
                    pk_table: keys.pk_table,
                    fk_catalog: keys.fk_catalog,
                    fk_schema: keys.fk_schema,
                    fk_table: keys.fk_table,
                },
                keys.max_rows,
            ),
            request::Body::FreeStmt(free) => {
                StatementHandler::free_stmt(backend, free.connection_id, free.statement_id)
            }
            request::Body::FreeCursor(free) => {
                StatementHandler::free_cursor(backend, free.connection_id, free.statement_id)
            }
            request::Body::DescribeParam(describe) => {
                return RoutingResult {
                    response: ResponseFactory::describe_param_response(
                        request_id,
                        StatementHandler::describe_param(
                            backend,
                            describe.connection_id,
                            describe.statement_id,
                            describe.parameter_number,
                        ),
                    ),
                    close: false,
                };
            }
            request::Body::SetAttribute(set) => {
                let reply = if set.scope == AttributeScope::Statement as i32 {
                    StatementHandler::set_attribute(
                        backend,
                        set.connection_id,
                        set.statement_id,
                        set.attribute,
                        set.value,
                    )
                } else if set.scope == AttributeScope::Connection as i32 {
                    ConnectionHandler::set_attribute(
                        backend,
                        set.connection_id,
                        set.attribute,
                        set.value,
                    )
                } else {
                    ResponseFactory::attribute_failure("HY092", "unsupported attribute scope")
                };
                return RoutingResult {
                    response: ResponseFactory::attribute_response(request_id, reply),
                    close: false,
                };
            }
            request::Body::GetAttribute(get) => {
                let reply = if get.scope == AttributeScope::Statement as i32 {
                    StatementHandler::get_attribute(
                        backend,
                        get.connection_id,
                        get.statement_id,
                        get.attribute,
                    )
                } else if get.scope == AttributeScope::Connection as i32 {
                    ConnectionHandler::get_attribute(backend, get.connection_id, get.attribute)
                } else {
                    ResponseFactory::attribute_failure("HY092", "unsupported attribute scope")
                };
                return RoutingResult {
                    response: ResponseFactory::attribute_response(request_id, reply),
                    close: false,
                };
            }
            request::Body::Cancel(cancel) => {
                return RoutingResult {
                    response: ResponseFactory::cancel(request_id, cancel.target_request_id),
                    close: false,
                };
            }
        };

        RoutingResult {
            response: ResponseFactory::response(request_id, response::Body::Operation(operation)),
            close,
        }
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{
        AuthConfigRequest, AuthMaterial, AuthMethod, CertificateAuth, CertificateStore,
        ConnectRequest, EnumerateRequest, EnumerateScope, HelloRequest, IntegratedAuth, OAuth2Auth,
        RefreshAuthRequest, Request, StoreCertificate, auth_material, certificate_auth, request,
        response,
    };

    use super::RequestRouter;
    use crate::PROTOCOL_VERSION;
    use crate::backend::Backend;
    use crate::model::CancelFlag;
    use crate::test_support::backend;

    fn request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    #[test]
    fn hello_advertises_auth_refresh() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(1, request::Body::Hello(HelloRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Hello(hello)) => {
                assert!(hello.supports_auth_refresh);
                assert!(hello.supports_auth_material);
                assert!(hello.supports_auth_config);
                assert!(hello.supports_static_cursor);
                assert!(hello.supports_cancel);
            }
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn hello_declares_the_starter_gaps() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(1, request::Body::Hello(HelloRequest::default())),
            &mut backend,
            CancelFlag::default(),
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
            }
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn hello_advertises_supports_integrated_auth() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(1, request::Body::Hello(HelloRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Hello(hello)) => assert!(hello.supports_integrated_auth),
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn hello_advertises_supports_certificate_auth() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(1, request::Body::Hello(HelloRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Hello(hello)) => assert!(hello.supports_certificate_auth),
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn hello_omits_the_enumeration_capability() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(1, request::Body::Hello(HelloRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Hello(hello)) => assert!(!hello.supports_enumeration),
            other => panic!("expected a hello reply, got {other:?}"),
        }
    }

    #[test]
    fn enumerate_request_is_refused_as_unsupported() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(
                31,
                request::Body::Enumerate(EnumerateRequest {
                    connection_id: 1,
                    scope: EnumerateScope::Schemas as i32,
                    max_items: 0,
                }),
            ),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Operation(reply)) => {
                assert!(!reply.success);
                assert_eq!(reply.sql_state, "HYC00");
            }
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    #[test]
    fn end_tran_request_is_refused_as_unsupported() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(
                32,
                request::Body::EndTran(flex_odbc_proto::EndTranRequest {
                    connection_id: 1,
                    operation: flex_odbc_proto::EndTranOperation::Commit as i32,
                }),
            ),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Operation(reply)) => {
                assert!(!reply.success);
                assert_eq!(reply.sql_state, "HYC00");
            }
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    #[test]
    fn auth_config_lists_certificate() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(2, request::Body::AuthConfig(AuthConfigRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::AuthConfig(reply)) => assert!(
                reply.methods.contains(&(AuthMethod::Certificate as i32)),
                "{:?}",
                reply.methods
            ),
            other => panic!("expected an auth_config reply, got {other:?}"),
        }
    }

    #[test]
    fn accepts_the_certificate_marker() {
        let mut backend = backend();
        let connection_id = backend.alloc_connect().connection_id;
        let routed = RequestRouter::route(
            request(
                3,
                request::Body::Connect(ConnectRequest {
                    connection_id,
                    connection_string:
                        "DSN=mock;CertificateThumbprint=0123456789abcdef0123456789abcdef01234567"
                            .to_owned(),
                    auth: Some(AuthMaterial {
                        kind: Some(auth_material::Kind::Certificate(CertificateAuth {
                            source: Some(certificate_auth::Source::Store(StoreCertificate {
                                store: CertificateStore::CurrentUser as i32,
                                thumbprint: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                            })),
                        })),
                    }),
                }),
            ),
            &mut backend,
            CancelFlag::default(),
        );
        match routed.response.body {
            Some(response::Body::Operation(reply)) => {
                assert!(reply.success, "{}", reply.error_message);
            }
            other => panic!("expected an operation reply, got {other:?}"),
        }
        assert_eq!(backend.certificate_source(connection_id), Some("store"));
    }

    #[test]
    fn auth_config_lists_integrated() {
        let mut backend = backend();
        let routed = RequestRouter::route(
            request(2, request::Body::AuthConfig(AuthConfigRequest::default())),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::AuthConfig(reply)) => assert!(
                reply.methods.contains(&(AuthMethod::Integrated as i32)),
                "{:?}",
                reply.methods
            ),
            other => panic!("expected an auth_config reply, got {other:?}"),
        }
    }

    #[test]
    fn accepts_the_integrated_marker() {
        let mut backend = backend();
        let connection_id = backend.alloc_connect().connection_id;
        for allow_ui in [false, true] {
            let routed = RequestRouter::route(
                request(
                    3,
                    request::Body::Connect(ConnectRequest {
                        connection_id,
                        connection_string: "DSN=mock;Trusted_Connection=yes".to_owned(),
                        auth: Some(AuthMaterial {
                            kind: Some(auth_material::Kind::Integrated(IntegratedAuth {
                                allow_ui,
                            })),
                        }),
                    }),
                ),
                &mut backend,
                CancelFlag::default(),
            );
            match routed.response.body {
                Some(response::Body::Operation(reply)) => {
                    assert!(reply.success, "{}", reply.error_message);
                }
                other => panic!("expected an operation reply, got {other:?}"),
            }
            assert_eq!(backend.integrated_allow_ui(connection_id), Some(allow_ui));
        }
    }

    #[test]
    fn rejects_an_unknown_auth_family() {
        let mut backend = backend();
        let connection_id = backend.alloc_connect().connection_id;
        let routed = RequestRouter::route(
            request(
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
            ),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::Operation(reply)) => {
                assert!(!reply.success);
                assert_eq!(reply.sql_state, "28000");
            }
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    #[test]
    fn refresh_auth_replies_with_its_own_body() {
        let mut backend = backend();
        let connection_id = backend.alloc_connect().connection_id;
        assert!(backend.connect(connection_id, "DSN=mock", None).success);

        let routed = RequestRouter::route(
            request(
                2,
                request::Body::RefreshAuth(RefreshAuthRequest {
                    connection_id,
                    auth: Some(OAuth2Auth {
                        access_token: "refreshed".to_owned(),
                        token_type: "Bearer".to_owned(),
                        ..Default::default()
                    }),
                }),
            ),
            &mut backend,
            CancelFlag::default(),
        );

        match routed.response.body {
            Some(response::Body::RefreshAuth(reply)) => {
                assert!(reply.success);
                assert!(reply.sql_state.is_empty());
            }
            other => panic!("expected a refresh_auth reply, got {other:?}"),
        }
    }
}
