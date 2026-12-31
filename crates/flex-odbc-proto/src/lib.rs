//! Generated protobuf types for the flex-odbc sidecar protocol.
//!
//! The contract is the flat set of `proto/*.proto` files in the repository root.
//! `driver.proto` is the versioned envelope; the other files hold domain
//! messages. All files share package `dev.flexconnect.odbc`, so prost generates
//! a single module.

// The generated envelope's largest oneof variant is the auth-config reply; its
// size is a wire-shape choice, not a Rust-side layout defect.
#![allow(clippy::large_enum_variant)]

include!(concat!(env!("OUT_DIR"), "/dev.flexconnect.odbc.rs"));

include!(concat!(env!("OUT_DIR"), "/operation.rs"));

use zeroize::Zeroize;

/// The page size a sidecar uses when a page-carrying request leaves
/// `max_rows = 0`.
pub const PROTOCOL_DEFAULT_MAX_ROWS: u32 = 500;

/// The largest `max_rows` a sidecar honors; a larger request value is clamped,
/// not an error.
pub const PROTOCOL_MAX_ROWS: u32 = 10_000;

/// The default `max_bytes`: zero means no byte limit.
pub const PROTOCOL_DEFAULT_MAX_BYTES: u32 = 0;

/// The unary gRPC service binding for the same envelope (ADR 0007 section 2).
///
/// Generated from `proto/service.proto` into its own `OUT_DIR` subdirectory.
/// The stubs reference the message types in this crate through `extern_path`;
/// no envelope or domain message is duplicated.
pub mod grpc {
    include!(concat!(env!("OUT_DIR"), "/grpc/dev.flexconnect.odbc.rs"));
}

/// Re-export of the gRPC runtime so callers can name generated request,
/// response, and stream types without adding a second dependency.
pub use tonic;

impl Drop for OAuth2Auth {
    fn drop(&mut self) {
        self.access_token.zeroize();
    }
}

fn zeroize_oauth2_auth(auth: &mut OAuth2Auth) {
    auth.access_token.zeroize();
}

fn zeroize_auth_material(auth: &mut AuthMaterial) {
    let Some(kind) = auth.kind.as_mut() else {
        return;
    };
    match kind {
        auth_material::Kind::Basic(basic) => basic.password.zeroize(),
        auth_material::Kind::Bearer(bearer) => bearer.token.zeroize(),
        auth_material::Kind::ApiKey(api_key) => api_key.value.zeroize(),
        auth_material::Kind::Oauth2(oauth2) => zeroize_oauth2_auth(oauth2),
        auth_material::Kind::Certificate(certificate) => {
            if let Some(certificate_auth::Source::File(file)) = certificate.source.as_mut() {
                file.password.zeroize();
            }
        }
        auth_material::Kind::Anonymous(_)
        | auth_material::Kind::UidOnly(_)
        | auth_material::Kind::Integrated(_) => {}
    }
}

fn zeroize_cell(cell: Option<&mut Cell>) {
    let Some(cell) = cell else {
        return;
    };
    let Some(value) = cell.value.as_mut() else {
        return;
    };
    match value.kind.as_mut() {
        Some(value::Kind::Text(text)) => text.zeroize(),
        Some(value::Kind::Binary(binary)) => binary.zeroize(),
        _ => {}
    }
}

fn zeroize_parameter(parameter: &mut Parameter) {
    zeroize_cell(parameter.value.as_mut());
    for cell in &mut parameter.values {
        zeroize_cell(Some(cell));
    }
}

/// Zeroize every secret-bearing field of a request body in place.
pub fn zeroize_body(body: &mut request::Body) {
    match body {
        request::Body::Connect(request) => {
            request.connection_string.zeroize();
            if let Some(auth) = request.auth.as_mut() {
                zeroize_auth_material(auth);
            }
        }
        request::Body::BrowseConnect(request) => {
            request.in_connection_string.zeroize();
            if let Some(auth) = request.auth.as_mut() {
                zeroize_auth_material(auth);
            }
        }
        request::Body::AuthConfig(request) => {
            request.connection_string.zeroize();
        }
        request::Body::RefreshAuth(request) => {
            if let Some(auth) = request.auth.as_mut() {
                zeroize_oauth2_auth(auth);
            }
        }
        request::Body::Prepare(request) => {
            request.query.zeroize();
        }
        request::Body::Execute(request) => {
            for parameter in &mut request.parameters {
                zeroize_parameter(parameter);
            }
        }
        request::Body::ExecDirect(request) => {
            request.query.zeroize();
            for parameter in &mut request.parameters {
                zeroize_parameter(parameter);
            }
        }
        request::Body::SetAttribute(request) => {
            if let Some(set_attribute_request::Value::Text(text)) = request.value.as_mut() {
                text.zeroize();
            }
        }
        request::Body::SetPos(request) => {
            for value in &mut request.values {
                zeroize_cell(value.value.as_mut());
            }
        }
        request::Body::Bulk(request) => {
            for row in &mut request.rows {
                for value in &mut row.values {
                    zeroize_cell(value.value.as_mut());
                }
            }
        }
        _ => {}
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        if let Some(body) = self.body.as_mut() {
            zeroize_body(body);
        }
    }
}

impl std::fmt::Debug for BasicAuth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BasicAuth")
            .field("user", &self.user)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl std::fmt::Debug for BearerAuth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BearerAuth")
            .field("token", &"<redacted>")
            .finish()
    }
}

impl std::fmt::Debug for ApiKeyAuth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApiKeyAuth")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .finish()
    }
}

impl std::fmt::Debug for OAuth2Auth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OAuth2Auth")
            .field("access_token", &"<redacted>")
            .field("token_type", &self.token_type)
            .field("expires_at_unix_seconds", &self.expires_at_unix_seconds)
            .field("scope", &self.scope)
            .field("issuer", &self.issuer)
            .finish()
    }
}

impl std::fmt::Debug for FileCertificate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileCertificate")
            .field("certificate_file", &self.certificate_file)
            .field("key_file", &self.key_file)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl std::fmt::Debug for ConnectRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectRequest")
            .field("connection_string", &"<redacted>")
            .field("connection_id", &self.connection_id)
            .field("auth", &self.auth)
            .finish()
    }
}

impl std::fmt::Debug for BrowseConnectRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BrowseConnectRequest")
            .field("connection_id", &self.connection_id)
            .field("in_connection_string", &"<redacted>")
            .field("auth", &self.auth)
            .finish()
    }
}

impl std::fmt::Debug for AuthConfigRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthConfigRequest")
            .field("connection_id", &self.connection_id)
            .field("connection_string", &"<redacted>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_auth_debug_redacts_the_password() {
        let message = BasicAuth {
            user: "u".to_owned(),
            password: "basic-sentinel".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "BasicAuth { user: \"u\", password: \"<redacted>\" }"
        );
        assert!(!rendered.contains("basic-sentinel"));
    }

    #[test]
    fn bearer_auth_debug_redacts_the_token() {
        let message = BearerAuth {
            token: "bearer-sentinel".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(rendered, "BearerAuth { token: \"<redacted>\" }");
        assert!(!rendered.contains("bearer-sentinel"));
    }

    #[test]
    fn api_key_auth_debug_redacts_the_value() {
        let message = ApiKeyAuth {
            name: "n".to_owned(),
            value: "api-key-sentinel".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "ApiKeyAuth { name: \"n\", value: \"<redacted>\" }"
        );
        assert!(!rendered.contains("api-key-sentinel"));
    }

    #[test]
    fn oauth2_auth_debug_redacts_the_access_token() {
        let message = OAuth2Auth {
            access_token: "oauth2-sentinel".to_owned(),
            token_type: "Bearer".to_owned(),
            expires_at_unix_seconds: 0,
            scope: "s".to_owned(),
            issuer: "i".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "OAuth2Auth { access_token: \"<redacted>\", token_type: \"Bearer\", expires_at_unix_seconds: 0, scope: \"s\", issuer: \"i\" }"
        );
        assert!(!rendered.contains("oauth2-sentinel"));
    }

    #[test]
    fn file_certificate_debug_redacts_the_password() {
        let message = FileCertificate {
            certificate_file: "C:\\c.pfx".to_owned(),
            key_file: "C:\\k.pem".to_owned(),
            password: "certificate-sentinel".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "FileCertificate { certificate_file: \"C:\\\\c.pfx\", key_file: \"C:\\\\k.pem\", password: \"<redacted>\" }"
        );
        assert!(!rendered.contains("certificate-sentinel"));
    }

    #[test]
    fn connect_request_debug_redacts_the_connection_string() {
        let message = ConnectRequest {
            connection_string: "DSN=x;PWD=connect-sentinel".to_owned(),
            connection_id: 7,
            auth: None,
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "ConnectRequest { connection_string: \"<redacted>\", connection_id: 7, auth: None }"
        );
        assert!(!rendered.contains("connect-sentinel"));
    }

    #[test]
    fn browse_connect_request_debug_redacts_the_connection_string() {
        let message = BrowseConnectRequest {
            connection_id: 7,
            in_connection_string: "DSN=x;PWD=browse-connect-sentinel".to_owned(),
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Basic(BasicAuth {
                    user: "u".to_owned(),
                    password: "browse-material-sentinel".to_owned(),
                })),
            }),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "BrowseConnectRequest { connection_id: 7, in_connection_string: \"<redacted>\", auth: Some(AuthMaterial { kind: Some(Basic(BasicAuth { user: \"u\", password: \"<redacted>\" })) }) }"
        );
        assert!(!rendered.contains("browse-connect-sentinel"));
        assert!(!rendered.contains("browse-material-sentinel"));
    }

    #[test]
    fn auth_config_request_debug_redacts_the_connection_string() {
        let message = AuthConfigRequest {
            connection_id: 7,
            connection_string: "DSN=x;PWD=auth-config-sentinel".to_owned(),
        };
        let rendered = format!("{message:?}");
        assert_eq!(
            rendered,
            "AuthConfigRequest { connection_id: 7, connection_string: \"<redacted>\" }"
        );
        assert!(!rendered.contains("auth-config-sentinel"));
    }

    fn text_cell(text: &str) -> Cell {
        Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Text(text.to_owned())),
            }),
        }
    }

    fn binary_cell() -> Cell {
        Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Binary(vec![1, 2, 3])),
            }),
        }
    }

    fn secret_parameter(text: &str) -> Parameter {
        Parameter {
            number: 1,
            sql_type: 12,
            value: Some(text_cell(text)),
            input_output_type: 0,
            values: vec![binary_cell()],
        }
    }

    fn assert_parameter_zeroized(parameter: &Parameter) {
        let Some(cell) = parameter.value.as_ref() else {
            panic!("expected the parameter cell");
        };
        let Some(value) = cell.value.as_ref() else {
            panic!("expected the parameter value");
        };
        match value.kind.as_ref() {
            Some(value::Kind::Text(text)) => assert!(text.is_empty()),
            other => panic!("expected a text parameter, got {other:?}"),
        }
        let Some(value) = parameter.values[0].value.as_ref() else {
            panic!("expected the parameter-array value");
        };
        match value.kind.as_ref() {
            Some(value::Kind::Binary(binary)) => assert!(binary.is_empty()),
            other => panic!("expected a binary parameter-array value, got {other:?}"),
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn zeroize_body_clears_secret_bearing_fields() {
        let mut connect = request::Body::Connect(ConnectRequest {
            connection_string: "connect-secret".to_owned(),
            connection_id: 1,
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "oauth-secret".to_owned(),
                    token_type: "Bearer".to_owned(),
                    expires_at_unix_seconds: 0,
                    scope: String::new(),
                    issuer: String::new(),
                })),
            }),
        });
        zeroize_body(&mut connect);
        let request::Body::Connect(connect) = connect else {
            panic!("expected connect");
        };
        assert!(connect.connection_string.is_empty());
        match connect.auth.as_ref().and_then(|auth| auth.kind.as_ref()) {
            Some(auth_material::Kind::Oauth2(oauth)) => assert!(oauth.access_token.is_empty()),
            other => panic!("expected oauth2 auth, got {other:?}"),
        }

        let mut refresh = request::Body::RefreshAuth(RefreshAuthRequest {
            connection_id: 1,
            auth: Some(OAuth2Auth {
                access_token: "refresh-secret".to_owned(),
                token_type: "Bearer".to_owned(),
                expires_at_unix_seconds: 0,
                scope: String::new(),
                issuer: String::new(),
            }),
        });
        zeroize_body(&mut refresh);
        let request::Body::RefreshAuth(refresh) = refresh else {
            panic!("expected refresh_auth");
        };
        assert!(refresh.auth.as_ref().expect("auth").access_token.is_empty());

        let mut execute = request::Body::Execute(ExecuteRequest {
            parameters: vec![secret_parameter("execute-secret")],
            ..Default::default()
        });
        zeroize_body(&mut execute);
        let request::Body::Execute(execute) = execute else {
            panic!("expected execute");
        };
        assert_parameter_zeroized(&execute.parameters[0]);

        let mut exec_direct = request::Body::ExecDirect(ExecDirectRequest {
            query: "exec-direct-secret".to_owned(),
            parameters: vec![secret_parameter("exec-direct-param-secret")],
            ..Default::default()
        });
        zeroize_body(&mut exec_direct);
        let request::Body::ExecDirect(exec_direct) = exec_direct else {
            panic!("expected exec_direct");
        };
        assert!(exec_direct.query.is_empty());
        assert_parameter_zeroized(&exec_direct.parameters[0]);

        let mut prepare = request::Body::Prepare(PrepareRequest {
            query: "prepare-secret".to_owned(),
            ..Default::default()
        });
        zeroize_body(&mut prepare);
        let request::Body::Prepare(prepare) = prepare else {
            panic!("expected prepare");
        };
        assert!(prepare.query.is_empty());

        let mut browse = request::Body::BrowseConnect(BrowseConnectRequest {
            connection_id: 1,
            in_connection_string: "browse-secret".to_owned(),
            auth: Some(AuthMaterial {
                kind: Some(auth_material::Kind::Basic(BasicAuth {
                    user: "u".to_owned(),
                    password: "browse-material-secret".to_owned(),
                })),
            }),
        });
        zeroize_body(&mut browse);
        let request::Body::BrowseConnect(browse) = browse else {
            panic!("expected browse_connect");
        };
        assert!(browse.in_connection_string.is_empty());
        match browse.auth.as_ref().and_then(|auth| auth.kind.as_ref()) {
            Some(auth_material::Kind::Basic(basic)) => {
                assert!(
                    basic.password.is_empty(),
                    "browse material password zeroized"
                );
            }
            other => panic!("expected Basic material, got {other:?}"),
        }

        let mut auth_config = request::Body::AuthConfig(AuthConfigRequest {
            connection_id: 1,
            connection_string: "auth-config-secret".to_owned(),
        });
        zeroize_body(&mut auth_config);
        let request::Body::AuthConfig(auth_config) = auth_config else {
            panic!("expected auth_config");
        };
        assert!(auth_config.connection_string.is_empty());

        let mut set_attribute = request::Body::SetAttribute(SetAttributeRequest {
            value: Some(set_attribute_request::Value::Text(
                "attribute-secret".to_owned(),
            )),
            ..Default::default()
        });
        zeroize_body(&mut set_attribute);
        let request::Body::SetAttribute(set_attribute) = set_attribute else {
            panic!("expected set_attribute");
        };
        match set_attribute.value.as_ref() {
            Some(set_attribute_request::Value::Text(text)) => assert!(text.is_empty()),
            other => panic!("expected text attribute value, got {other:?}"),
        }

        let mut set_pos = request::Body::SetPos(SetPosRequest {
            values: vec![SetPosValue {
                column: 1,
                value: Some(text_cell("set-pos-secret")),
            }],
            ..Default::default()
        });
        zeroize_body(&mut set_pos);
        let request::Body::SetPos(set_pos) = set_pos else {
            panic!("expected set_pos");
        };
        match set_pos.values[0]
            .value
            .as_ref()
            .and_then(|cell| cell.value.as_ref())
            .and_then(|value| value.kind.as_ref())
        {
            Some(value::Kind::Text(text)) => assert!(text.is_empty()),
            other => panic!("expected text set_pos value, got {other:?}"),
        }

        let mut bulk = request::Body::Bulk(BulkRequest {
            rows: vec![BulkRow {
                bookmark: 0,
                row_number: 1,
                values: vec![SetPosValue {
                    column: 1,
                    value: Some(binary_cell()),
                }],
            }],
            ..Default::default()
        });
        zeroize_body(&mut bulk);
        let request::Body::Bulk(bulk) = bulk else {
            panic!("expected bulk");
        };
        match bulk.rows[0].values[0]
            .value
            .as_ref()
            .and_then(|cell| cell.value.as_ref())
            .and_then(|value| value.kind.as_ref())
        {
            Some(value::Kind::Binary(binary)) => assert!(binary.is_empty()),
            other => panic!("expected binary bulk value, got {other:?}"),
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn operation_maps_every_request_body_variant() {
        let cases: [(Operation, request::Body, &str, bool); 38] = [
            (
                Operation::Hello,
                request::Body::Hello(Default::default()),
                "hello",
                false,
            ),
            (
                Operation::AllocEnv,
                request::Body::AllocEnv(Default::default()),
                "alloc_env",
                false,
            ),
            (
                Operation::FreeEnv,
                request::Body::FreeEnv(Default::default()),
                "free_env",
                false,
            ),
            (
                Operation::SetEnvAttr,
                request::Body::SetEnvAttr(Default::default()),
                "set_env_attr",
                false,
            ),
            (
                Operation::AllocConnect,
                request::Body::AllocConnect(Default::default()),
                "alloc_connect",
                false,
            ),
            (
                Operation::Connect,
                request::Body::Connect(Default::default()),
                "connect",
                true,
            ),
            (
                Operation::Disconnect,
                request::Body::Disconnect(Default::default()),
                "disconnect",
                false,
            ),
            (
                Operation::FreeConnect,
                request::Body::FreeConnect(Default::default()),
                "free_connect",
                false,
            ),
            (
                Operation::Prepare,
                request::Body::Prepare(Default::default()),
                "prepare",
                true,
            ),
            (
                Operation::Execute,
                request::Body::Execute(Default::default()),
                "execute",
                true,
            ),
            (
                Operation::ExecDirect,
                request::Body::ExecDirect(Default::default()),
                "exec_direct",
                true,
            ),
            (
                Operation::Fetch,
                request::Body::Fetch(Default::default()),
                "fetch",
                true,
            ),
            (
                Operation::FreeStmt,
                request::Body::FreeStmt(Default::default()),
                "free_stmt",
                false,
            ),
            (
                Operation::GetInfo,
                request::Body::GetInfo(Default::default()),
                "get_info",
                true,
            ),
            (
                Operation::GetTables,
                request::Body::GetTables(Default::default()),
                "get_tables",
                true,
            ),
            (
                Operation::GetColumns,
                request::Body::GetColumns(Default::default()),
                "get_columns",
                true,
            ),
            (
                Operation::DescribeParam,
                request::Body::DescribeParam(Default::default()),
                "describe_param",
                true,
            ),
            (
                Operation::GetPrimaryKeys,
                request::Body::GetPrimaryKeys(Default::default()),
                "get_primary_keys",
                true,
            ),
            (
                Operation::GetForeignKeys,
                request::Body::GetForeignKeys(Default::default()),
                "get_foreign_keys",
                true,
            ),
            (
                Operation::GetStatistics,
                request::Body::GetStatistics(Default::default()),
                "get_statistics",
                true,
            ),
            (
                Operation::GetProcedures,
                request::Body::GetProcedures(Default::default()),
                "get_procedures",
                true,
            ),
            (
                Operation::GetProcedureColumns,
                request::Body::GetProcedureColumns(Default::default()),
                "get_procedure_columns",
                true,
            ),
            (
                Operation::GetTablePrivileges,
                request::Body::GetTablePrivileges(Default::default()),
                "get_table_privileges",
                true,
            ),
            (
                Operation::GetColumnPrivileges,
                request::Body::GetColumnPrivileges(Default::default()),
                "get_column_privileges",
                true,
            ),
            (
                Operation::GetSpecialColumns,
                request::Body::GetSpecialColumns(Default::default()),
                "get_special_columns",
                true,
            ),
            (
                Operation::AuthConfig,
                request::Body::AuthConfig(Default::default()),
                "auth_config",
                false,
            ),
            (
                Operation::RefreshAuth,
                request::Body::RefreshAuth(Default::default()),
                "refresh_auth",
                true,
            ),
            (
                Operation::Cancel,
                request::Body::Cancel(Default::default()),
                "cancel",
                false,
            ),
            (
                Operation::SetAttribute,
                request::Body::SetAttribute(Default::default()),
                "set_attribute",
                true,
            ),
            (
                Operation::GetAttribute,
                request::Body::GetAttribute(Default::default()),
                "get_attribute",
                true,
            ),
            (
                Operation::FreeCursor,
                request::Body::FreeCursor(Default::default()),
                "free_cursor",
                false,
            ),
            (
                Operation::MoreResults,
                request::Body::MoreResults(Default::default()),
                "more_results",
                true,
            ),
            (
                Operation::SetPos,
                request::Body::SetPos(Default::default()),
                "set_pos",
                true,
            ),
            (
                Operation::Enumerate,
                request::Body::Enumerate(Default::default()),
                "enumerate",
                true,
            ),
            (
                Operation::GetTypeInfo,
                request::Body::GetTypeInfo(Default::default()),
                "get_type_info",
                true,
            ),
            (
                Operation::EndTran,
                request::Body::EndTran(Default::default()),
                "end_tran",
                true,
            ),
            (
                Operation::Bulk,
                request::Body::Bulk(Default::default()),
                "bulk",
                true,
            ),
            (
                Operation::BrowseConnect,
                request::Body::BrowseConnect(Default::default()),
                "browse_connect",
                true,
            ),
        ];
        for (operation, body, name, governed) in cases {
            assert_eq!(Operation::of(&body), operation);
            assert_eq!(operation.as_str(), name);
            assert_eq!(operation.governed(), governed);
            assert_eq!(operation.to_string(), name);
        }
    }

    #[test]
    fn operation_governed_partition_is_27_and_11() {
        let operations = [
            Operation::Hello,
            Operation::AllocEnv,
            Operation::FreeEnv,
            Operation::SetEnvAttr,
            Operation::AllocConnect,
            Operation::Connect,
            Operation::Disconnect,
            Operation::FreeConnect,
            Operation::Prepare,
            Operation::Execute,
            Operation::ExecDirect,
            Operation::Fetch,
            Operation::FreeStmt,
            Operation::GetInfo,
            Operation::GetTables,
            Operation::GetColumns,
            Operation::DescribeParam,
            Operation::GetPrimaryKeys,
            Operation::GetForeignKeys,
            Operation::GetStatistics,
            Operation::GetProcedures,
            Operation::GetProcedureColumns,
            Operation::GetTablePrivileges,
            Operation::GetColumnPrivileges,
            Operation::GetSpecialColumns,
            Operation::AuthConfig,
            Operation::RefreshAuth,
            Operation::Cancel,
            Operation::SetAttribute,
            Operation::GetAttribute,
            Operation::FreeCursor,
            Operation::MoreResults,
            Operation::SetPos,
            Operation::Enumerate,
            Operation::GetTypeInfo,
            Operation::EndTran,
            Operation::Bulk,
            Operation::BrowseConnect,
        ];
        let governed = operations.iter().filter(|op| op.governed()).count();
        assert_eq!(governed, 27);
        assert_eq!(operations.len() - governed, 11);
        let mut names: Vec<&str> = operations.iter().map(|op| op.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 38);
    }
}
