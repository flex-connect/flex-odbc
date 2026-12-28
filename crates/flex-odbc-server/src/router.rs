//! The typed capability-split router and its builder/factory helpers.
//!
//! A sidecar implements the capability traits in [`crate::capability`] and
//! registers the backends it supports on [`RouterBuilder`]. [`Router`] owns the
//! envelope decisions (protocol version and missing-body checks, hello
//! derivation, absent-capability `HYC00` replies, attribute-scope validation,
//! direct-call cancel refusal, and `free_env` close) and dispatches every typed
//! request to its capability. Transport concerns stay in `service.rs`.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use flex_odbc_proto::{
    AttributeResponse, AttributeScope, AuthConfigRequest, AuthConfigResponse,
    BrowseConnectResponse, BulkRequest, CancelResponse, ConnectRequest, DescribeParamRequest,
    DescribeParamResponse, DisconnectRequest, EndTranRequest, EnumerateRequest, EnumerateResponse,
    ExecDirectRequest, ExecuteRequest, FetchRequest, FreeConnectRequest, FreeCursorRequest,
    FreeStmtRequest, GetAttributeRequest, GetColumnPrivilegesRequest, GetColumnsRequest,
    GetForeignKeysRequest, GetInfoRequest, GetInfoResponse, GetInfoValue, GetPrimaryKeysRequest,
    GetProcedureColumnsRequest, GetProceduresRequest, GetSpecialColumnsRequest,
    GetStatisticsRequest, GetTablePrivilegesRequest, GetTablesRequest, GetTypeInfoRequest,
    HelloResponse, MoreResultsRequest, OperationResponse, OperationStatus, PrepareRequest,
    RefreshAuthRequest, RefreshAuthResponse, Request, Response, SetAttributeRequest,
    SetEnvAttrRequest, SetPosRequest, request, response,
};

use crate::capability::{
    AttributeBackend, AuthConfigBackend, AuthRefreshBackend, BulkBackend, CatalogBackend,
    ConnectionBackend, EndTranBackend, EnumerationBackend, EnvironmentBackend, InfoBackend,
    SetPosBackend, StatementBackend, TypeInfoBackend,
};
use crate::service::PROTOCOL_VERSION;
use crate::session::{CancelToken, SessionFactory, SessionHandler, SessionReply};

/// The ODBC catalog function names derived into `unimplemented_functions` when
/// no [`CatalogBackend`] is registered, in fixed order.
const CATALOG_FUNCTIONS: [&str; 10] = [
    "SQLTables",
    "SQLColumns",
    "SQLPrimaryKeys",
    "SQLForeignKeys",
    "SQLStatistics",
    "SQLProcedures",
    "SQLProcedureColumns",
    "SQLTablePrivileges",
    "SQLColumnPrivileges",
    "SQLSpecialColumns",
];

/// The attribute function names derived into `unimplemented_functions` when no
/// [`AttributeBackend`] is registered, in fixed order.
const ATTRIBUTE_FUNCTIONS: [&str; 4] = [
    "SQLSetStmtAttr",
    "SQLGetStmtAttr",
    "SQLSetConnectAttr",
    "SQLGetConnectAttr",
];

/// The non-derivable hello fields a sidecar advertises.
///
/// Derived fields (`supports_auth_config`, `supports_auth_refresh`,
/// `supports_set_pos`, `supports_enumeration`, `supports_type_info`,
/// `supports_transactions`) come from backend registration on the builder.
#[derive(Debug, Clone)]
pub struct Capabilities {
    /// The implementation name reported in [`HelloResponse::implementation`].
    pub implementation: String,
    /// ODBC functions the sidecar declares unimplemented, in declared order.
    pub unimplemented_functions: Vec<String>,
    /// Whether the sidecar can process a cancel request.
    pub supports_cancel: bool,
    /// Whether the sidecar understands structured authentication material.
    pub supports_auth_material: bool,
    /// Whether the sidecar can serve a static cursor snapshot.
    pub supports_static_cursor: bool,
    /// Whether the sidecar can serve bookmark fetches.
    pub supports_bookmarks: bool,
    /// Whether execute replies carry output parameter records.
    pub supports_output_parameters: bool,
    /// Whether the sidecar can run the integrated authentication exchange.
    pub supports_integrated_auth: bool,
    /// Whether the sidecar can load certificate authentication material.
    pub supports_certificate_auth: bool,
    /// Whether the sidecar reads and writes wide decimals.
    pub supports_wide_decimal: bool,
    /// Whether the sidecar accepts raw SQL text and owns dialect handling.
    pub supports_raw_sql: bool,
    /// Whether the sidecar answers `SQLGetInfo(SQL_TXN_CAPABLE)`.
    pub supports_txn_capable: bool,
    /// Whether the sidecar populates the hello `get_info_values`.
    pub supports_get_info_advertisement: bool,
    /// Environment-scoped `SQLGetInfo` values advertised in the hello.
    pub get_info_values: Vec<GetInfoValue>,
    /// Whether the sidecar can execute parameter arrays.
    pub supports_parameter_arrays: bool,
    /// Whether the sidecar answers `SQLGetInfo(SQL_USER_NAME)`.
    pub supports_user_name: bool,
}

/// Why [`RouterBuilder::build`] could not build a [`Router`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterError {
    /// A required capability slot was not registered.
    MissingCapability(&'static str),
}

impl fmt::Display for RouterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCapability(name) => {
                write!(formatter, "missing required capability: {name}")
            }
        }
    }
}

impl std::error::Error for RouterError {}

/// Builds a [`Router`] from a [`Capabilities`] value and its registered
/// capability backends.
pub struct RouterBuilder {
    capabilities: Capabilities,
    environment: Option<Box<dyn EnvironmentBackend>>,
    connection: Option<Box<dyn ConnectionBackend>>,
    statement: Option<Box<dyn StatementBackend>>,
    catalog: Option<Box<dyn CatalogBackend>>,
    attributes: Option<Box<dyn AttributeBackend>>,
    info: Option<Box<dyn InfoBackend>>,
    set_pos: Option<Box<dyn SetPosBackend>>,
    bulk: Option<Box<dyn BulkBackend>>,
    auth_refresh: Option<Box<dyn AuthRefreshBackend>>,
    enumeration: Option<Box<dyn EnumerationBackend>>,
    auth_config: Option<Box<dyn AuthConfigBackend>>,
    type_info: Option<Box<dyn TypeInfoBackend>>,
    end_tran: Option<Box<dyn EndTranBackend>>,
}

impl RouterBuilder {
    /// Starts a builder with the given hello capabilities and no backends.
    pub fn new(capabilities: Capabilities) -> Self {
        Self {
            capabilities,
            environment: None,
            connection: None,
            statement: None,
            catalog: None,
            attributes: None,
            info: None,
            set_pos: None,
            bulk: None,
            auth_refresh: None,
            enumeration: None,
            auth_config: None,
            type_info: None,
            end_tran: None,
        }
    }

    /// Registers the required environment backend.
    pub fn environment(mut self, backend: impl EnvironmentBackend) -> Self {
        self.environment = Some(Box::new(backend));
        self
    }

    /// Registers the required connection backend.
    pub fn connection(mut self, backend: impl ConnectionBackend) -> Self {
        self.connection = Some(Box::new(backend));
        self
    }

    /// Registers the required statement backend.
    pub fn statement(mut self, backend: impl StatementBackend) -> Self {
        self.statement = Some(Box::new(backend));
        self
    }

    /// Registers the optional catalog backend.
    pub fn catalog(mut self, backend: impl CatalogBackend) -> Self {
        self.catalog = Some(Box::new(backend));
        self
    }

    /// Registers the optional attribute backend.
    pub fn attributes(mut self, backend: impl AttributeBackend) -> Self {
        self.attributes = Some(Box::new(backend));
        self
    }

    /// Registers the optional `SQLGetInfo` backend.
    pub fn info(mut self, backend: impl InfoBackend) -> Self {
        self.info = Some(Box::new(backend));
        self
    }

    /// Registers the optional positioned-update backend.
    pub fn set_pos(mut self, backend: impl SetPosBackend) -> Self {
        self.set_pos = Some(Box::new(backend));
        self
    }

    /// Registers the optional bulk-operation backend.
    pub fn bulk(mut self, backend: impl BulkBackend) -> Self {
        self.bulk = Some(Box::new(backend));
        self
    }

    /// Registers the optional authentication refresh backend.
    pub fn auth_refresh(mut self, backend: impl AuthRefreshBackend) -> Self {
        self.auth_refresh = Some(Box::new(backend));
        self
    }

    /// Registers the optional enumeration backend.
    pub fn enumeration(mut self, backend: impl EnumerationBackend) -> Self {
        self.enumeration = Some(Box::new(backend));
        self
    }

    /// Registers the optional authentication configuration backend.
    pub fn auth_config(mut self, backend: impl AuthConfigBackend) -> Self {
        self.auth_config = Some(Box::new(backend));
        self
    }

    /// Registers the optional type catalog backend.
    pub fn type_info(mut self, backend: impl TypeInfoBackend) -> Self {
        self.type_info = Some(Box::new(backend));
        self
    }

    /// Registers the optional transaction completion backend.
    pub fn end_tran(mut self, backend: impl EndTranBackend) -> Self {
        self.end_tran = Some(Box::new(backend));
        self
    }

    /// Builds the router, requiring the environment, connection, and statement
    /// backends in that order.
    pub fn build(self) -> Result<Router, RouterError> {
        let environment = self
            .environment
            .ok_or(RouterError::MissingCapability("environment"))?;
        let connection = self
            .connection
            .ok_or(RouterError::MissingCapability("connection"))?;
        let statement = self
            .statement
            .ok_or(RouterError::MissingCapability("statement"))?;
        Ok(Router {
            capabilities: self.capabilities,
            environment,
            connection,
            statement,
            catalog: self.catalog,
            attributes: self.attributes,
            info: self.info,
            set_pos: self.set_pos,
            bulk: self.bulk,
            auth_refresh: self.auth_refresh,
            enumeration: self.enumeration,
            auth_config: self.auth_config,
            type_info: self.type_info,
            end_tran: self.end_tran,
        })
    }
}

/// The typed router: owns the envelope decisions and dispatches every
/// `request::Body` variant to its capability backend.
pub struct Router {
    capabilities: Capabilities,
    environment: Box<dyn EnvironmentBackend>,
    connection: Box<dyn ConnectionBackend>,
    statement: Box<dyn StatementBackend>,
    catalog: Option<Box<dyn CatalogBackend>>,
    attributes: Option<Box<dyn AttributeBackend>>,
    info: Option<Box<dyn InfoBackend>>,
    set_pos: Option<Box<dyn SetPosBackend>>,
    bulk: Option<Box<dyn BulkBackend>>,
    auth_refresh: Option<Box<dyn AuthRefreshBackend>>,
    enumeration: Option<Box<dyn EnumerationBackend>>,
    auth_config: Option<Box<dyn AuthConfigBackend>>,
    type_info: Option<Box<dyn TypeInfoBackend>>,
    end_tran: Option<Box<dyn EndTranBackend>>,
}

impl Router {
    /// Builds the hello reply from `Capabilities` and registered optional
    /// capabilities.
    fn hello(&self) -> HelloResponse {
        HelloResponse {
            version: PROTOCOL_VERSION,
            implementation: self.capabilities.implementation.clone(),
            supports_cancel: self.capabilities.supports_cancel,
            supports_auth_material: self.capabilities.supports_auth_material,
            supports_auth_config: self.auth_config.is_some(),
            supports_static_cursor: self.capabilities.supports_static_cursor,
            supports_auth_refresh: self.auth_refresh.is_some(),
            supports_output_parameters: self.capabilities.supports_output_parameters,
            supports_integrated_auth: self.capabilities.supports_integrated_auth,
            supports_bookmarks: self.capabilities.supports_bookmarks,
            supports_set_pos: self.set_pos.is_some(),
            supports_bulk_operations: self.bulk.is_some(),
            supports_browse_connect: false,
            supports_certificate_auth: self.capabilities.supports_certificate_auth,
            supports_enumeration: self.enumeration.is_some(),
            supports_wide_decimal: self.capabilities.supports_wide_decimal,
            supports_raw_sql: self.capabilities.supports_raw_sql,
            supports_type_info: self.type_info.is_some(),
            supports_txn_capable: self.capabilities.supports_txn_capable,
            supports_get_info_advertisement: self.capabilities.supports_get_info_advertisement,
            get_info_values: self.capabilities.get_info_values.clone(),
            supports_parameter_arrays: self.capabilities.supports_parameter_arrays,
            supports_transactions: self.end_tran.is_some(),
            supports_user_name: self.capabilities.supports_user_name,
            unimplemented_functions: self.unimplemented_functions(),
        }
    }

    /// Merges the declared unimplemented functions with the names derived from
    /// absent optional capabilities, preserving order and collapsing duplicates.
    fn unimplemented_functions(&self) -> Vec<String> {
        let mut names = Vec::new();
        for name in &self.capabilities.unimplemented_functions {
            push_unique(&mut names, name);
        }
        if self.catalog.is_none() {
            for name in CATALOG_FUNCTIONS {
                push_unique(&mut names, name);
            }
        }
        if self.attributes.is_none() {
            for name in ATTRIBUTE_FUNCTIONS {
                push_unique(&mut names, name);
            }
        }
        if self.info.is_none() {
            push_unique(&mut names, "SQLGetInfo");
        }
        if self.set_pos.is_none() {
            push_unique(&mut names, "SQLSetPos");
        }
        if self.bulk.is_none() {
            push_unique(&mut names, "SQLBulkOperations");
        }
        names
    }

    fn set_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
        match AttributeScope::try_from(request.scope) {
            Ok(AttributeScope::Statement) => match &mut self.attributes {
                Some(backend) => backend.set_statement_attribute(request),
                None => unsupported_attribute("set_attribute"),
            },
            Ok(AttributeScope::Connection) => match &mut self.attributes {
                Some(backend) => backend.set_connection_attribute(request),
                None => unsupported_attribute("set_attribute"),
            },
            Ok(AttributeScope::Unspecified) | Err(_) => unsupported_scope(),
        }
    }

    fn get_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
        match AttributeScope::try_from(request.scope) {
            Ok(AttributeScope::Statement) => match &mut self.attributes {
                Some(backend) => backend.get_statement_attribute(request),
                None => unsupported_attribute("get_attribute"),
            },
            Ok(AttributeScope::Connection) => match &mut self.attributes {
                Some(backend) => backend.get_connection_attribute(request),
                None => unsupported_attribute("get_attribute"),
            },
            Ok(AttributeScope::Unspecified) | Err(_) => unsupported_scope(),
        }
    }

    /// Dispatches a catalog request to the registered catalog backend.
    fn catalog_operation(
        &mut self,
        request: CatalogRequest,
        token: &CancelToken,
    ) -> OperationResponse {
        match request {
            CatalogRequest::Tables(request) => {
                self.catalog_call(token, "get_tables", |backend, token| {
                    backend.get_tables(request, token)
                })
            }
            CatalogRequest::Columns(request) => {
                self.catalog_call(token, "get_columns", |backend, token| {
                    backend.get_columns(request, token)
                })
            }
            CatalogRequest::PrimaryKeys(request) => {
                self.catalog_call(token, "get_primary_keys", |backend, token| {
                    backend.get_primary_keys(request, token)
                })
            }
            CatalogRequest::ForeignKeys(request) => {
                self.catalog_call(token, "get_foreign_keys", |backend, token| {
                    backend.get_foreign_keys(request, token)
                })
            }
            CatalogRequest::Statistics(request) => {
                self.catalog_call(token, "get_statistics", |backend, token| {
                    backend.get_statistics(request, token)
                })
            }
            CatalogRequest::Procedures(request) => {
                self.catalog_call(token, "get_procedures", |backend, token| {
                    backend.get_procedures(request, token)
                })
            }
            CatalogRequest::ProcedureColumns(request) => {
                self.catalog_call(token, "get_procedure_columns", |backend, token| {
                    backend.get_procedure_columns(request, token)
                })
            }
            CatalogRequest::TablePrivileges(request) => {
                self.catalog_call(token, "get_table_privileges", |backend, token| {
                    backend.get_table_privileges(request, token)
                })
            }
            CatalogRequest::ColumnPrivileges(request) => {
                self.catalog_call(token, "get_column_privileges", |backend, token| {
                    backend.get_column_privileges(request, token)
                })
            }
            CatalogRequest::SpecialColumns(request) => {
                self.catalog_call(token, "get_special_columns", |backend, token| {
                    backend.get_special_columns(request, token)
                })
            }
        }
    }

    fn catalog_call<F>(&mut self, token: &CancelToken, name: &str, call: F) -> OperationResponse
    where
        F: FnOnce(&mut dyn CatalogBackend, &CancelToken) -> OperationResponse,
    {
        match &mut self.catalog {
            Some(backend) => call(backend.as_mut(), token),
            None => unsupported_operation(name),
        }
    }
}

/// The ten catalog request bodies routed through [`Router::catalog_operation`].
enum CatalogRequest {
    Tables(GetTablesRequest),
    Columns(GetColumnsRequest),
    PrimaryKeys(GetPrimaryKeysRequest),
    ForeignKeys(GetForeignKeysRequest),
    Statistics(GetStatisticsRequest),
    Procedures(GetProceduresRequest),
    ProcedureColumns(GetProcedureColumnsRequest),
    TablePrivileges(GetTablePrivilegesRequest),
    ColumnPrivileges(GetColumnPrivilegesRequest),
    SpecialColumns(GetSpecialColumnsRequest),
}

impl SessionHandler for Router {
    #[allow(clippy::too_many_lines)]
    fn call(&mut self, mut request: Request, token: CancelToken) -> SessionReply {
        let request_id = request.request_id;
        if request.protocol_version != PROTOCOL_VERSION {
            let response = Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: false,
                    sql_state: "08001".to_owned(),
                    error_message: "unsupported protocol version".to_owned(),
                    status: OperationStatus::Error as i32,
                    ..OperationResponse::default()
                })),
            };
            return SessionReply {
                response,
                close: true,
            };
        }
        let Some(body) = request.body.take() else {
            let response = Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: false,
                    sql_state: "08001".to_owned(),
                    error_message: "request had no body".to_owned(),
                    status: OperationStatus::Error as i32,
                    ..OperationResponse::default()
                })),
            };
            return SessionReply {
                response,
                close: true,
            };
        };
        let (body, close) = match body {
            request::Body::Hello(_hello) => (response::Body::Hello(self.hello()), false),
            request::Body::AllocEnv(_alloc_env) => (
                response::Body::Operation(self.environment.alloc_env()),
                false,
            ),
            request::Body::FreeEnv(_free_env) => {
                self.environment.free_env();
                (
                    response::Body::Operation(OperationResponse {
                        success: true,
                        status: OperationStatus::Success as i32,
                        ..OperationResponse::default()
                    }),
                    true,
                )
            }
            request::Body::SetEnvAttr(set_env_attr) => (
                response::Body::Operation(self.environment.set_env_attr(set_env_attr)),
                false,
            ),
            request::Body::AllocConnect(_alloc_connect) => (
                response::Body::Operation(self.connection.alloc_connect()),
                false,
            ),
            request::Body::Connect(connect) => (
                response::Body::Operation(self.connection.connect(connect)),
                false,
            ),
            request::Body::Disconnect(disconnect) => (
                response::Body::Operation(self.connection.disconnect(disconnect)),
                false,
            ),
            request::Body::FreeConnect(free_connect) => (
                response::Body::Operation(self.connection.free_connect(free_connect)),
                false,
            ),
            request::Body::Prepare(prepare) => (
                response::Body::Operation(self.statement.prepare(prepare, &token)),
                false,
            ),
            request::Body::Execute(execute) => (
                response::Body::Operation(self.statement.execute(execute, &token)),
                false,
            ),
            request::Body::ExecDirect(exec_direct) => (
                response::Body::Operation(self.statement.exec_direct(exec_direct, &token)),
                false,
            ),
            request::Body::Fetch(fetch) => (
                response::Body::Operation(self.statement.fetch(fetch, &token)),
                false,
            ),
            request::Body::FreeStmt(free_stmt) => (
                response::Body::Operation(self.statement.free_stmt(free_stmt)),
                false,
            ),
            request::Body::GetInfo(get_info) => {
                let reply = match &mut self.info {
                    Some(backend) => backend.get_info(get_info),
                    None => unsupported_info(),
                };
                (response::Body::GetInfo(reply), false)
            }
            request::Body::GetTables(get_tables) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::Tables(get_tables), &token),
                ),
                false,
            ),
            request::Body::GetColumns(get_columns) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::Columns(get_columns), &token),
                ),
                false,
            ),
            request::Body::DescribeParam(describe_param) => (
                response::Body::DescribeParam(self.statement.describe_param(describe_param)),
                false,
            ),
            request::Body::GetPrimaryKeys(get_primary_keys) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::PrimaryKeys(get_primary_keys), &token),
                ),
                false,
            ),
            request::Body::GetForeignKeys(get_foreign_keys) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::ForeignKeys(get_foreign_keys), &token),
                ),
                false,
            ),
            request::Body::GetStatistics(get_statistics) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::Statistics(get_statistics), &token),
                ),
                false,
            ),
            request::Body::GetProcedures(get_procedures) => (
                response::Body::Operation(
                    self.catalog_operation(CatalogRequest::Procedures(get_procedures), &token),
                ),
                false,
            ),
            request::Body::GetProcedureColumns(get_procedure_columns) => (
                response::Body::Operation(self.catalog_operation(
                    CatalogRequest::ProcedureColumns(get_procedure_columns),
                    &token,
                )),
                false,
            ),
            request::Body::GetTablePrivileges(get_table_privileges) => (
                response::Body::Operation(self.catalog_operation(
                    CatalogRequest::TablePrivileges(get_table_privileges),
                    &token,
                )),
                false,
            ),
            request::Body::GetColumnPrivileges(get_column_privileges) => (
                response::Body::Operation(self.catalog_operation(
                    CatalogRequest::ColumnPrivileges(get_column_privileges),
                    &token,
                )),
                false,
            ),
            request::Body::GetSpecialColumns(get_special_columns) => (
                response::Body::Operation(self.catalog_operation(
                    CatalogRequest::SpecialColumns(get_special_columns),
                    &token,
                )),
                false,
            ),
            request::Body::AuthConfig(auth_config) => {
                let reply = match &mut self.auth_config {
                    Some(backend) => backend.auth_config(auth_config),
                    None => unsupported_auth_config(),
                };
                (response::Body::AuthConfig(reply), false)
            }
            request::Body::RefreshAuth(refresh_auth) => {
                let reply = match &mut self.auth_refresh {
                    Some(backend) => backend.refresh_auth(refresh_auth),
                    None => unsupported_refresh_auth(),
                };
                (response::Body::RefreshAuth(reply), false)
            }
            request::Body::Cancel(cancel) => (
                response::Body::Cancel(CancelResponse {
                    target_request_id: cancel.target_request_id,
                    accepted: false,
                    success: false,
                    sql_state: "HYC00".to_owned(),
                    error_message: "the sidecar does not support cancellation".to_owned(),
                    diagnostics: Vec::new(),
                }),
                false,
            ),
            request::Body::SetAttribute(set_attribute) => {
                let reply = self.set_attribute(set_attribute);
                (response::Body::Attribute(reply), false)
            }
            request::Body::GetAttribute(get_attribute) => {
                let reply = self.get_attribute(get_attribute);
                (response::Body::Attribute(reply), false)
            }
            request::Body::FreeCursor(free_cursor) => (
                response::Body::Operation(self.statement.free_cursor(free_cursor)),
                false,
            ),
            request::Body::MoreResults(more_results) => (
                response::Body::Operation(self.statement.more_results(more_results, &token)),
                false,
            ),
            request::Body::SetPos(set_pos) => {
                let reply = match &mut self.set_pos {
                    Some(backend) => backend.set_pos(set_pos),
                    None => unsupported_operation("set_pos"),
                };
                (response::Body::Operation(reply), false)
            }
            request::Body::Bulk(bulk) => {
                let reply = match &mut self.bulk {
                    Some(backend) => backend.bulk(bulk),
                    None => unsupported_operation("bulk"),
                };
                (response::Body::Operation(reply), false)
            }
            request::Body::Enumerate(enumerate) => {
                let reply = match &mut self.enumeration {
                    Some(backend) => backend.enumerate(enumerate),
                    None => EnumerateResponse::default(),
                };
                (response::Body::Enumerate(reply), false)
            }
            request::Body::GetTypeInfo(get_type_info) => {
                let reply = match &mut self.type_info {
                    Some(backend) => backend.get_type_info(get_type_info, &token),
                    None => unsupported_operation("get_type_info"),
                };
                (response::Body::Operation(reply), false)
            }
            request::Body::EndTran(end_tran) => {
                let reply = match &mut self.end_tran {
                    Some(backend) => backend.end_tran(end_tran),
                    None => unsupported_operation("end_tran"),
                };
                (response::Body::Operation(reply), false)
            }
            request::Body::BrowseConnect(_browse) => (
                response::Body::BrowseConnect(unsupported_browse_connect()),
                false,
            ),
        };
        SessionReply {
            response: Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            },
            close,
        }
    }

    fn connected_count(&self) -> usize {
        self.connection.connected_count()
    }

    fn close(&mut self) {
        self.environment.free_env();
    }
}

fn push_unique(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|existing| existing == name) {
        names.push(name.to_owned());
    }
}

fn unsupported_operation(operation: &str) -> OperationResponse {
    OperationResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: format!("the sidecar does not support {operation}"),
        status: OperationStatus::Error as i32,
        ..OperationResponse::default()
    }
}

fn unsupported_info() -> GetInfoResponse {
    GetInfoResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: format!("the sidecar does not support {}", "get_info"),
        value: None,
        diagnostics: Vec::new(),
    }
}

fn unsupported_attribute(operation: &str) -> AttributeResponse {
    AttributeResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: format!("the sidecar does not support {operation}"),
        status: OperationStatus::Error as i32,
        value: None,
        diagnostics: Vec::new(),
    }
}

fn unsupported_scope() -> AttributeResponse {
    AttributeResponse {
        success: false,
        sql_state: "HY092".to_owned(),
        error_message: "unsupported attribute scope".to_owned(),
        status: OperationStatus::Error as i32,
        value: None,
        diagnostics: Vec::new(),
    }
}

fn unsupported_refresh_auth() -> RefreshAuthResponse {
    RefreshAuthResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: format!("the sidecar does not support {}", "refresh_auth"),
        diagnostics: Vec::new(),
    }
}

fn unsupported_auth_config() -> AuthConfigResponse {
    AuthConfigResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: format!("the sidecar does not support {}", "auth_config"),
        ..AuthConfigResponse::default()
    }
}

fn unsupported_browse_connect() -> BrowseConnectResponse {
    BrowseConnectResponse {
        success: false,
        sql_state: "HYC00".to_owned(),
        error_message: "the sidecar does not support browse_connect".to_owned(),
        complete: false,
        out_connection_string: String::new(),
        diagnostics: Vec::new(),
    }
}

/// Shares one thread-safe backend across several capability slots.
///
/// Every tactic call takes the mutex for the duration of the call and recovers
/// a poisoned lock, so a panic in one backend call leaves the session usable.
pub struct Shared<B>(Arc<Mutex<B>>);

impl<B> Shared<B> {
    /// Wraps `backend` in a shared handle.
    pub fn new(backend: B) -> Self {
        Self(Arc::new(Mutex::new(backend)))
    }

    fn lock(&self) -> MutexGuard<'_, B> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl<B> Clone for Shared<B> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<B: EnvironmentBackend> EnvironmentBackend for Shared<B> {
    fn alloc_env(&mut self) -> OperationResponse {
        self.lock().alloc_env()
    }

    fn free_env(&mut self) {
        self.lock().free_env();
    }

    fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse {
        self.lock().set_env_attr(request)
    }
}

impl<B: ConnectionBackend> ConnectionBackend for Shared<B> {
    fn alloc_connect(&mut self) -> OperationResponse {
        self.lock().alloc_connect()
    }

    fn connect(&mut self, request: ConnectRequest) -> OperationResponse {
        self.lock().connect(request)
    }

    fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse {
        self.lock().disconnect(request)
    }

    fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse {
        self.lock().free_connect(request)
    }

    fn connected_count(&self) -> usize {
        self.lock().connected_count()
    }
}

impl<B: StatementBackend> StatementBackend for Shared<B> {
    fn prepare(&mut self, request: PrepareRequest, cancel: &CancelToken) -> OperationResponse {
        self.lock().prepare(request, cancel)
    }

    fn execute(&mut self, request: ExecuteRequest, cancel: &CancelToken) -> OperationResponse {
        self.lock().execute(request, cancel)
    }

    fn exec_direct(
        &mut self,
        request: ExecDirectRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().exec_direct(request, cancel)
    }

    fn fetch(&mut self, request: FetchRequest, cancel: &CancelToken) -> OperationResponse {
        self.lock().fetch(request, cancel)
    }

    fn free_stmt(&mut self, request: FreeStmtRequest) -> OperationResponse {
        self.lock().free_stmt(request)
    }

    fn free_cursor(&mut self, request: FreeCursorRequest) -> OperationResponse {
        self.lock().free_cursor(request)
    }

    fn more_results(
        &mut self,
        request: MoreResultsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().more_results(request, cancel)
    }

    fn describe_param(&mut self, request: DescribeParamRequest) -> DescribeParamResponse {
        self.lock().describe_param(request)
    }
}

impl<B: CatalogBackend> CatalogBackend for Shared<B> {
    fn get_tables(&mut self, request: GetTablesRequest, cancel: &CancelToken) -> OperationResponse {
        self.lock().get_tables(request, cancel)
    }

    fn get_columns(
        &mut self,
        request: GetColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_columns(request, cancel)
    }

    fn get_primary_keys(
        &mut self,
        request: GetPrimaryKeysRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_primary_keys(request, cancel)
    }

    fn get_foreign_keys(
        &mut self,
        request: GetForeignKeysRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_foreign_keys(request, cancel)
    }

    fn get_statistics(
        &mut self,
        request: GetStatisticsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_statistics(request, cancel)
    }

    fn get_procedures(
        &mut self,
        request: GetProceduresRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_procedures(request, cancel)
    }

    fn get_procedure_columns(
        &mut self,
        request: GetProcedureColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_procedure_columns(request, cancel)
    }

    fn get_table_privileges(
        &mut self,
        request: GetTablePrivilegesRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_table_privileges(request, cancel)
    }

    fn get_column_privileges(
        &mut self,
        request: GetColumnPrivilegesRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_column_privileges(request, cancel)
    }

    fn get_special_columns(
        &mut self,
        request: GetSpecialColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_special_columns(request, cancel)
    }
}

impl<B: AttributeBackend> AttributeBackend for Shared<B> {
    fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
        self.lock().set_statement_attribute(request)
    }

    fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
        self.lock().get_statement_attribute(request)
    }

    fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
        self.lock().set_connection_attribute(request)
    }

    fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
        self.lock().get_connection_attribute(request)
    }
}

impl<B: InfoBackend> InfoBackend for Shared<B> {
    fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse {
        self.lock().get_info(request)
    }
}

impl<B: SetPosBackend> SetPosBackend for Shared<B> {
    fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse {
        self.lock().set_pos(request)
    }
}

impl<B: BulkBackend> BulkBackend for Shared<B> {
    fn bulk(&mut self, request: BulkRequest) -> OperationResponse {
        self.lock().bulk(request)
    }
}

impl<B: AuthRefreshBackend> AuthRefreshBackend for Shared<B> {
    fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse {
        self.lock().refresh_auth(request)
    }
}

impl<B: EnumerationBackend> EnumerationBackend for Shared<B> {
    fn enumerate(&mut self, request: EnumerateRequest) -> EnumerateResponse {
        self.lock().enumerate(request)
    }
}

impl<B: AuthConfigBackend> AuthConfigBackend for Shared<B> {
    fn auth_config(&mut self, request: AuthConfigRequest) -> AuthConfigResponse {
        self.lock().auth_config(request)
    }
}

impl<B: TypeInfoBackend> TypeInfoBackend for Shared<B> {
    fn get_type_info(
        &mut self,
        request: GetTypeInfoRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        self.lock().get_type_info(request, cancel)
    }
}

impl<B: EndTranBackend> EndTranBackend for Shared<B> {
    fn end_tran(&mut self, request: EndTranRequest) -> OperationResponse {
        self.lock().end_tran(request)
    }
}

/// A [`SessionFactory`] that builds a [`Router`] for each accepted channel
/// through a caller-supplied constructor.
pub struct RouterSessionFactory<F> {
    factory: F,
}

impl<F> RouterSessionFactory<F>
where
    F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static,
{
    /// Wraps `factory` so each channel gets the router it constructs.
    pub fn new(factory: F) -> Self {
        Self { factory }
    }
}

impl<F> SessionFactory for RouterSessionFactory<F>
where
    F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static,
{
    type Session = Router;

    fn create(&self) -> Result<Router, String> {
        (self.factory)().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use flex_odbc_proto::{AuthMethod, HelloRequest, get_info_value, set_attribute_request};

    use crate::session::SessionSlot;

    use super::*;

    #[derive(Clone, Default)]
    struct RecordingHandle {
        log: Arc<Mutex<Vec<String>>>,
        cancel_log: Arc<Mutex<Vec<(String, bool)>>>,
        free_env_calls: Arc<AtomicUsize>,
        released: Arc<AtomicBool>,
    }

    impl RecordingHandle {
        fn entries(&self) -> Vec<String> {
            self.log.lock().expect("the log lock").clone()
        }

        fn clear(&self) {
            self.log.lock().expect("the log lock").clear();
        }

        fn cancel_entries(&self) -> Vec<(String, bool)> {
            self.cancel_log.lock().expect("the cancel log lock").clone()
        }

        fn clear_cancels(&self) {
            self.cancel_log.lock().expect("the cancel log lock").clear();
        }

        fn free_env_calls(&self) -> usize {
            self.free_env_calls.load(Ordering::SeqCst)
        }

        fn released(&self) -> bool {
            self.released.load(Ordering::SeqCst)
        }
    }

    struct RecordingBackend {
        handle: RecordingHandle,
        connected: usize,
    }

    impl RecordingBackend {
        fn new(handle: RecordingHandle, connected: usize) -> Self {
            Self { handle, connected }
        }

        fn record(&self, entry: impl Into<String>) {
            self.handle
                .log
                .lock()
                .expect("the log lock")
                .push(entry.into());
        }

        fn record_cancel(&self, method: &str, cancel: &CancelToken) {
            self.handle
                .cancel_log
                .lock()
                .expect("the cancel log lock")
                .push((method.to_owned(), cancel.is_cancelled()));
        }
    }

    fn recorded_operation() -> OperationResponse {
        OperationResponse {
            success: true,
            connection_id: 77,
            ..OperationResponse::default()
        }
    }

    fn recorded_attribute() -> AttributeResponse {
        AttributeResponse {
            success: true,
            status: OperationStatus::Success as i32,
            ..AttributeResponse::default()
        }
    }

    fn recorded_auth_config() -> AuthConfigResponse {
        AuthConfigResponse {
            success: true,
            error_message: "auth config recorded".to_owned(),
            methods: vec![AuthMethod::Basic as i32, AuthMethod::Certificate as i32],
            ..AuthConfigResponse::default()
        }
    }

    fn recorded_refresh_auth() -> RefreshAuthResponse {
        RefreshAuthResponse {
            success: true,
            error_message: "refresh recorded".to_owned(),
            ..RefreshAuthResponse::default()
        }
    }

    fn recorded_enumerate() -> EnumerateResponse {
        EnumerateResponse {
            supported: true,
            success: true,
            names: vec!["schema_one".to_owned(), "schema_two".to_owned()],
            truncated: true,
            ..EnumerateResponse::default()
        }
    }

    impl EnvironmentBackend for RecordingBackend {
        fn alloc_env(&mut self) -> OperationResponse {
            self.record("alloc_env");
            recorded_operation()
        }

        fn free_env(&mut self) {
            self.record("free_env");
            self.handle.free_env_calls.fetch_add(1, Ordering::SeqCst);
            self.handle.released.store(true, Ordering::SeqCst);
        }

        fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse {
            self.record(format!("set_env_attr:{request:?}"));
            recorded_operation()
        }
    }

    impl ConnectionBackend for RecordingBackend {
        fn alloc_connect(&mut self) -> OperationResponse {
            self.record("alloc_connect");
            recorded_operation()
        }

        fn connect(&mut self, request: ConnectRequest) -> OperationResponse {
            self.record(format!("connect:{request:?}"));
            recorded_operation()
        }

        fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse {
            self.record(format!("disconnect:{request:?}"));
            recorded_operation()
        }

        fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse {
            self.record(format!("free_connect:{request:?}"));
            recorded_operation()
        }

        fn connected_count(&self) -> usize {
            self.record("connected_count");
            self.connected
        }
    }

    impl StatementBackend for RecordingBackend {
        fn prepare(&mut self, request: PrepareRequest, cancel: &CancelToken) -> OperationResponse {
            self.record_cancel("prepare", cancel);
            self.record(format!("prepare:{request:?}"));
            recorded_operation()
        }

        fn execute(&mut self, request: ExecuteRequest, cancel: &CancelToken) -> OperationResponse {
            self.record_cancel("execute", cancel);
            self.record(format!("execute:{request:?}"));
            recorded_operation()
        }

        fn exec_direct(
            &mut self,
            request: ExecDirectRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("exec_direct", cancel);
            self.record(format!("exec_direct:{request:?}"));
            recorded_operation()
        }

        fn fetch(&mut self, request: FetchRequest, cancel: &CancelToken) -> OperationResponse {
            self.record_cancel("fetch", cancel);
            self.record(format!("fetch:{request:?}"));
            recorded_operation()
        }

        fn free_stmt(&mut self, request: FreeStmtRequest) -> OperationResponse {
            self.record(format!("free_stmt:{request:?}"));
            recorded_operation()
        }

        fn free_cursor(&mut self, request: FreeCursorRequest) -> OperationResponse {
            self.record(format!("free_cursor:{request:?}"));
            recorded_operation()
        }

        fn more_results(
            &mut self,
            request: MoreResultsRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("more_results", cancel);
            self.record(format!("more_results:{request:?}"));
            recorded_operation()
        }

        fn describe_param(&mut self, request: DescribeParamRequest) -> DescribeParamResponse {
            self.record(format!("describe_param:{request:?}"));
            DescribeParamResponse {
                success: true,
                ..DescribeParamResponse::default()
            }
        }
    }

    impl CatalogBackend for RecordingBackend {
        fn get_tables(
            &mut self,
            request: GetTablesRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_tables", cancel);
            self.record(format!("get_tables:{request:?}"));
            recorded_operation()
        }

        fn get_columns(
            &mut self,
            request: GetColumnsRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_columns", cancel);
            self.record(format!("get_columns:{request:?}"));
            recorded_operation()
        }

        fn get_primary_keys(
            &mut self,
            request: GetPrimaryKeysRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_primary_keys", cancel);
            self.record(format!("get_primary_keys:{request:?}"));
            recorded_operation()
        }

        fn get_foreign_keys(
            &mut self,
            request: GetForeignKeysRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_foreign_keys", cancel);
            self.record(format!("get_foreign_keys:{request:?}"));
            recorded_operation()
        }

        fn get_statistics(
            &mut self,
            request: GetStatisticsRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_statistics", cancel);
            self.record(format!("get_statistics:{request:?}"));
            recorded_operation()
        }

        fn get_procedures(
            &mut self,
            request: GetProceduresRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_procedures", cancel);
            self.record(format!("get_procedures:{request:?}"));
            recorded_operation()
        }

        fn get_procedure_columns(
            &mut self,
            request: GetProcedureColumnsRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_procedure_columns", cancel);
            self.record(format!("get_procedure_columns:{request:?}"));
            recorded_operation()
        }

        fn get_table_privileges(
            &mut self,
            request: GetTablePrivilegesRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_table_privileges", cancel);
            self.record(format!("get_table_privileges:{request:?}"));
            recorded_operation()
        }

        fn get_column_privileges(
            &mut self,
            request: GetColumnPrivilegesRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_column_privileges", cancel);
            self.record(format!("get_column_privileges:{request:?}"));
            recorded_operation()
        }

        fn get_special_columns(
            &mut self,
            request: GetSpecialColumnsRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_special_columns", cancel);
            self.record(format!("get_special_columns:{request:?}"));
            recorded_operation()
        }
    }

    impl AttributeBackend for RecordingBackend {
        fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
            self.record(format!("set_statement_attribute:{request:?}"));
            recorded_attribute()
        }

        fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
            self.record(format!("get_statement_attribute:{request:?}"));
            recorded_attribute()
        }

        fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
            self.record(format!("set_connection_attribute:{request:?}"));
            recorded_attribute()
        }

        fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
            self.record(format!("get_connection_attribute:{request:?}"));
            recorded_attribute()
        }
    }

    impl InfoBackend for RecordingBackend {
        fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse {
            self.record(format!("get_info:{request:?}"));
            GetInfoResponse {
                success: true,
                ..GetInfoResponse::default()
            }
        }
    }

    impl SetPosBackend for RecordingBackend {
        fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse {
            self.record(format!("set_pos:{request:?}"));
            recorded_operation()
        }
    }

    impl BulkBackend for RecordingBackend {
        fn bulk(&mut self, request: BulkRequest) -> OperationResponse {
            self.record(format!("bulk:{request:?}"));
            recorded_operation()
        }
    }

    impl AuthRefreshBackend for RecordingBackend {
        fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse {
            self.record(format!("refresh_auth:{request:?}"));
            recorded_refresh_auth()
        }
    }

    impl EnumerationBackend for RecordingBackend {
        fn enumerate(&mut self, request: EnumerateRequest) -> EnumerateResponse {
            self.record(format!("enumerate:{request:?}"));
            recorded_enumerate()
        }
    }

    impl AuthConfigBackend for RecordingBackend {
        fn auth_config(&mut self, request: AuthConfigRequest) -> AuthConfigResponse {
            self.record(format!("auth_config:{request:?}"));
            recorded_auth_config()
        }
    }

    impl TypeInfoBackend for RecordingBackend {
        fn get_type_info(
            &mut self,
            request: GetTypeInfoRequest,
            cancel: &CancelToken,
        ) -> OperationResponse {
            self.record_cancel("get_type_info", cancel);
            self.record(format!("get_type_info:{request:?}"));
            recorded_operation()
        }
    }

    impl EndTranBackend for RecordingBackend {
        fn end_tran(&mut self, request: EndTranRequest) -> OperationResponse {
            self.record(format!("end_tran:{request:?}"));
            recorded_operation()
        }
    }

    fn default_capabilities() -> Capabilities {
        Capabilities {
            implementation: "test-sidecar".to_owned(),
            unimplemented_functions: Vec::new(),
            supports_cancel: false,
            supports_auth_material: false,
            supports_static_cursor: false,
            supports_bookmarks: false,
            supports_output_parameters: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
            supports_wide_decimal: false,
            supports_raw_sql: false,
            supports_txn_capable: false,
            supports_get_info_advertisement: false,
            get_info_values: Vec::new(),
            supports_parameter_arrays: false,
            supports_user_name: false,
        }
    }

    fn request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    fn build_full_router(capabilities: Capabilities) -> (Router, RecordingHandle) {
        let handle = RecordingHandle::default();
        let shared = Shared::new(RecordingBackend::new(handle.clone(), 0));
        let router = RouterBuilder::new(capabilities)
            .environment(shared.clone())
            .connection(shared.clone())
            .statement(shared.clone())
            .catalog(shared.clone())
            .attributes(shared.clone())
            .info(shared.clone())
            .set_pos(shared.clone())
            .bulk(shared.clone())
            .auth_refresh(shared.clone())
            .enumeration(shared.clone())
            .auth_config(shared.clone())
            .type_info(shared.clone())
            .end_tran(shared)
            .build()
            .expect("the full router builds");
        (router, handle)
    }

    fn build_required_router(
        capabilities: Capabilities,
        connected: usize,
    ) -> (Router, RecordingHandle) {
        let handle = RecordingHandle::default();
        let shared = Shared::new(RecordingBackend::new(handle.clone(), connected));
        let router = RouterBuilder::new(capabilities)
            .environment(shared.clone())
            .connection(shared.clone())
            .statement(shared)
            .build()
            .expect("the required router builds");
        (router, handle)
    }

    fn operation(response: &Response) -> &OperationResponse {
        match &response.body {
            Some(response::Body::Operation(operation)) => operation,
            Some(_) => panic!("expected Operation, got another body"),
            None => panic!("expected Operation, got no body"),
        }
    }

    fn hello_response(response: &Response) -> &HelloResponse {
        match &response.body {
            Some(response::Body::Hello(hello)) => hello,
            Some(_) => panic!("expected Hello, got another body"),
            None => panic!("expected Hello, got no body"),
        }
    }

    fn get_info_response(response: &Response) -> &GetInfoResponse {
        match &response.body {
            Some(response::Body::GetInfo(info)) => info,
            Some(_) => panic!("expected GetInfo, got another body"),
            None => panic!("expected GetInfo, got no body"),
        }
    }

    fn auth_config_response(response: &Response) -> &AuthConfigResponse {
        match &response.body {
            Some(response::Body::AuthConfig(config)) => config,
            Some(_) => panic!("expected AuthConfig, got another body"),
            None => panic!("expected AuthConfig, got no body"),
        }
    }

    fn refresh_auth_response(response: &Response) -> &RefreshAuthResponse {
        match &response.body {
            Some(response::Body::RefreshAuth(refresh)) => refresh,
            Some(_) => panic!("expected RefreshAuth, got another body"),
            None => panic!("expected RefreshAuth, got no body"),
        }
    }

    fn attribute_response(response: &Response) -> &AttributeResponse {
        match &response.body {
            Some(response::Body::Attribute(attribute)) => attribute,
            Some(_) => panic!("expected Attribute, got another body"),
            None => panic!("expected Attribute, got no body"),
        }
    }

    fn enumerate_response(response: &Response) -> &EnumerateResponse {
        match &response.body {
            Some(response::Body::Enumerate(enumerate)) => enumerate,
            Some(_) => panic!("expected Enumerate, got another body"),
            None => panic!("expected Enumerate, got no body"),
        }
    }

    fn cancel_response(response: &Response) -> &CancelResponse {
        match &response.body {
            Some(response::Body::Cancel(cancel)) => cancel,
            Some(_) => panic!("expected Cancel, got another body"),
            None => panic!("expected Cancel, got no body"),
        }
    }

    fn entry_is(entry: &str, method: &str) -> bool {
        entry == method
            || entry
                .strip_prefix(method)
                .is_some_and(|rest| rest.starts_with(':'))
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn router_dispatches_every_request_body_variant() {
        let (mut router, handle) = build_full_router(default_capabilities());
        macro_rules! dispatch {
            ($body:expr, $variant:ident, $method:expr) => {{
                handle.clear();
                let response = router
                    .call(request(1, $body), CancelToken::default())
                    .response;
                assert!(
                    matches!(response.body, Some(response::Body::$variant(_))),
                    "expected {} body for {}",
                    stringify!($variant),
                    stringify!($variant)
                );
                match $method {
                    Some(method) => {
                        let entries = handle.entries();
                        assert!(!entries.is_empty(), "expected a {method} call");
                        assert!(
                            entry_is(&entries[0], method),
                            "expected {method}, got {:?}",
                            entries
                        );
                    }
                    None => assert!(
                        handle.entries().is_empty(),
                        "unexpected backend call for {}: {:?}",
                        stringify!($variant),
                        handle.entries()
                    ),
                }
            }};
        }
        dispatch!(
            request::Body::Hello(HelloRequest::default()),
            Hello,
            None::<&str>
        );
        dispatch!(
            request::Body::AllocEnv(Default::default()),
            Operation,
            Some("alloc_env")
        );
        dispatch!(
            request::Body::FreeEnv(Default::default()),
            Operation,
            Some("free_env")
        );
        dispatch!(
            request::Body::SetEnvAttr(SetEnvAttrRequest::default()),
            Operation,
            Some("set_env_attr")
        );
        dispatch!(
            request::Body::AllocConnect(Default::default()),
            Operation,
            Some("alloc_connect")
        );
        dispatch!(
            request::Body::Connect(ConnectRequest::default()),
            Operation,
            Some("connect")
        );
        dispatch!(
            request::Body::Disconnect(DisconnectRequest::default()),
            Operation,
            Some("disconnect")
        );
        dispatch!(
            request::Body::FreeConnect(FreeConnectRequest::default()),
            Operation,
            Some("free_connect")
        );
        dispatch!(
            request::Body::Prepare(PrepareRequest::default()),
            Operation,
            Some("prepare")
        );
        dispatch!(
            request::Body::Execute(ExecuteRequest::default()),
            Operation,
            Some("execute")
        );
        dispatch!(
            request::Body::ExecDirect(ExecDirectRequest::default()),
            Operation,
            Some("exec_direct")
        );
        dispatch!(
            request::Body::Fetch(FetchRequest::default()),
            Operation,
            Some("fetch")
        );
        dispatch!(
            request::Body::FreeStmt(FreeStmtRequest::default()),
            Operation,
            Some("free_stmt")
        );
        dispatch!(
            request::Body::GetInfo(GetInfoRequest::default()),
            GetInfo,
            Some("get_info")
        );
        dispatch!(
            request::Body::GetTables(GetTablesRequest::default()),
            Operation,
            Some("get_tables")
        );
        dispatch!(
            request::Body::GetColumns(GetColumnsRequest::default()),
            Operation,
            Some("get_columns")
        );
        dispatch!(
            request::Body::DescribeParam(DescribeParamRequest::default()),
            DescribeParam,
            Some("describe_param")
        );
        dispatch!(
            request::Body::GetPrimaryKeys(GetPrimaryKeysRequest::default()),
            Operation,
            Some("get_primary_keys")
        );
        dispatch!(
            request::Body::GetForeignKeys(GetForeignKeysRequest::default()),
            Operation,
            Some("get_foreign_keys")
        );
        dispatch!(
            request::Body::GetStatistics(GetStatisticsRequest::default()),
            Operation,
            Some("get_statistics")
        );
        dispatch!(
            request::Body::GetProcedures(GetProceduresRequest::default()),
            Operation,
            Some("get_procedures")
        );
        dispatch!(
            request::Body::GetProcedureColumns(GetProcedureColumnsRequest::default()),
            Operation,
            Some("get_procedure_columns")
        );
        dispatch!(
            request::Body::GetTablePrivileges(GetTablePrivilegesRequest::default()),
            Operation,
            Some("get_table_privileges")
        );
        dispatch!(
            request::Body::GetColumnPrivileges(GetColumnPrivilegesRequest::default()),
            Operation,
            Some("get_column_privileges")
        );
        dispatch!(
            request::Body::GetSpecialColumns(GetSpecialColumnsRequest::default()),
            Operation,
            Some("get_special_columns")
        );
        dispatch!(
            request::Body::AuthConfig(AuthConfigRequest::default()),
            AuthConfig,
            Some("auth_config")
        );
        dispatch!(
            request::Body::RefreshAuth(RefreshAuthRequest::default()),
            RefreshAuth,
            Some("refresh_auth")
        );
        dispatch!(
            request::Body::Cancel(Default::default()),
            Cancel,
            None::<&str>
        );
        dispatch!(
            request::Body::SetAttribute(SetAttributeRequest {
                scope: AttributeScope::Statement as i32,
                ..SetAttributeRequest::default()
            }),
            Attribute,
            Some("set_statement_attribute")
        );
        dispatch!(
            request::Body::GetAttribute(GetAttributeRequest {
                scope: AttributeScope::Statement as i32,
                ..GetAttributeRequest::default()
            }),
            Attribute,
            Some("get_statement_attribute")
        );
        dispatch!(
            request::Body::SetAttribute(SetAttributeRequest {
                scope: AttributeScope::Connection as i32,
                ..SetAttributeRequest::default()
            }),
            Attribute,
            Some("set_connection_attribute")
        );
        dispatch!(
            request::Body::GetAttribute(GetAttributeRequest {
                scope: AttributeScope::Connection as i32,
                ..GetAttributeRequest::default()
            }),
            Attribute,
            Some("get_connection_attribute")
        );
        dispatch!(
            request::Body::FreeCursor(FreeCursorRequest::default()),
            Operation,
            Some("free_cursor")
        );
        dispatch!(
            request::Body::MoreResults(MoreResultsRequest::default()),
            Operation,
            Some("more_results")
        );
        dispatch!(
            request::Body::SetPos(SetPosRequest::default()),
            Operation,
            Some("set_pos")
        );
        dispatch!(
            request::Body::Enumerate(EnumerateRequest::default()),
            Enumerate,
            Some("enumerate")
        );
        dispatch!(
            request::Body::GetTypeInfo(GetTypeInfoRequest::default()),
            Operation,
            Some("get_type_info")
        );
        dispatch!(
            request::Body::EndTran(EndTranRequest::default()),
            Operation,
            Some("end_tran")
        );
        let _ = &mut router;
    }

    #[test]
    fn router_echoes_request_id_and_protocol_version() {
        let (mut router, _handle) = build_full_router(default_capabilities());
        let bodies = [
            request::Body::Hello(HelloRequest::default()),
            request::Body::AllocEnv(Default::default()),
            request::Body::Cancel(Default::default()),
        ];
        for (index, body) in bodies.into_iter().enumerate() {
            let request_id = 10 + index as u64;
            let reply = router.call(request(request_id, body), CancelToken::default());
            assert_eq!(reply.response.request_id, request_id);
            assert_eq!(reply.response.protocol_version, 1);
        }
        let error_request = Request {
            protocol_version: 2,
            request_id: 99,
            body: Some(request::Body::Hello(HelloRequest::default())),
        };
        let error_reply = router.call(error_request, CancelToken::default());
        assert_eq!(error_reply.response.request_id, 99);
        assert_eq!(error_reply.response.protocol_version, 1);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn router_passes_typed_request_messages_to_capabilities() {
        let (mut router, handle) = build_full_router(default_capabilities());
        handle.clear();
        macro_rules! forwarded {
            ($variant:ident, $method:literal, $value:expr) => {{
                let typed = $value;
                let expected = format!("{}:{:?}", $method, typed);
                handle.clear();
                let reply = router.call(
                    request(7, request::Body::$variant(typed)),
                    CancelToken::default(),
                );
                assert!(!reply.close);
                let entries = handle.entries();
                assert_eq!(
                    entries.last().map(String::as_str),
                    Some(expected.as_str()),
                    "method {}",
                    $method
                );
            }};
        }
        forwarded!(
            SetEnvAttr,
            "set_env_attr",
            SetEnvAttrRequest {
                attribute: 201,
                value: 77
            }
        );
        forwarded!(
            Connect,
            "connect",
            ConnectRequest {
                connection_string: "DSN=typed".to_owned(),
                connection_id: 11,
                auth: None,
            }
        );
        forwarded!(
            Disconnect,
            "disconnect",
            DisconnectRequest { connection_id: 12 }
        );
        forwarded!(
            FreeConnect,
            "free_connect",
            FreeConnectRequest { connection_id: 13 }
        );
        forwarded!(
            Prepare,
            "prepare",
            PrepareRequest {
                connection_id: 14,
                statement_id: 15,
                query: "SELECT 14".to_owned(),
            }
        );
        forwarded!(
            Execute,
            "execute",
            ExecuteRequest {
                connection_id: 16,
                statement_id: 17,
                max_rows: 18,
                parameters: Vec::new(),
                static_cursor: true,
                row_limit: 19,
                max_bytes: 20,
            }
        );
        forwarded!(
            ExecDirect,
            "exec_direct",
            ExecDirectRequest {
                connection_id: 21,
                statement_id: 22,
                query: "SELECT 21".to_owned(),
                max_rows: 23,
                parameters: Vec::new(),
                static_cursor: false,
                row_limit: 24,
                max_bytes: 25,
            }
        );
        forwarded!(
            Fetch,
            "fetch",
            FetchRequest {
                connection_id: 26,
                statement_id: 27,
                max_rows: 28,
                start_row: 29,
                bookmark: 30,
                bookmark_offset: -31,
                max_bytes: 32,
            }
        );
        forwarded!(
            GetInfo,
            "get_info",
            GetInfoRequest {
                connection_id: 33,
                info_type: 34
            }
        );
        forwarded!(
            GetTables,
            "get_tables",
            GetTablesRequest {
                connection_id: 35,
                statement_id: 36,
                table: Some("typed_table".to_owned()),
                ..GetTablesRequest::default()
            }
        );
        forwarded!(
            GetColumns,
            "get_columns",
            GetColumnsRequest {
                connection_id: 37,
                statement_id: 38,
                column: Some("typed_column".to_owned()),
                ..GetColumnsRequest::default()
            }
        );
        forwarded!(
            DescribeParam,
            "describe_param",
            DescribeParamRequest {
                connection_id: 39,
                statement_id: 40,
                parameter_number: 41,
            }
        );
        forwarded!(
            GetPrimaryKeys,
            "get_primary_keys",
            GetPrimaryKeysRequest {
                connection_id: 42,
                statement_id: 43,
                table: "typed_pk".to_owned(),
                ..GetPrimaryKeysRequest::default()
            }
        );
        forwarded!(
            GetForeignKeys,
            "get_foreign_keys",
            GetForeignKeysRequest {
                connection_id: 44,
                statement_id: 45,
                pk_table: Some("pk_table".to_owned()),
                ..GetForeignKeysRequest::default()
            }
        );
        forwarded!(
            GetStatistics,
            "get_statistics",
            GetStatisticsRequest {
                connection_id: 46,
                statement_id: 47,
                table: "stats_table".to_owned(),
                ..GetStatisticsRequest::default()
            }
        );
        forwarded!(
            GetProcedures,
            "get_procedures",
            GetProceduresRequest {
                connection_id: 48,
                statement_id: 49,
                proc: Some("typed_proc".to_owned()),
                ..GetProceduresRequest::default()
            }
        );
        forwarded!(
            GetProcedureColumns,
            "get_procedure_columns",
            GetProcedureColumnsRequest {
                connection_id: 50,
                statement_id: 51,
                proc: Some("proc".to_owned()),
                column: Some("proc_column".to_owned()),
                ..GetProcedureColumnsRequest::default()
            }
        );
        forwarded!(
            GetTablePrivileges,
            "get_table_privileges",
            GetTablePrivilegesRequest {
                connection_id: 52,
                statement_id: 53,
                table: Some("priv_table".to_owned()),
                ..GetTablePrivilegesRequest::default()
            }
        );
        forwarded!(
            GetColumnPrivileges,
            "get_column_privileges",
            GetColumnPrivilegesRequest {
                connection_id: 54,
                statement_id: 55,
                column: Some("priv_column".to_owned()),
                ..GetColumnPrivilegesRequest::default()
            }
        );
        forwarded!(
            GetSpecialColumns,
            "get_special_columns",
            GetSpecialColumnsRequest {
                connection_id: 56,
                statement_id: 57,
                table: "special_table".to_owned(),
                ..GetSpecialColumnsRequest::default()
            }
        );
        forwarded!(
            AuthConfig,
            "auth_config",
            AuthConfigRequest {
                connection_id: 58,
                connection_string: "DSN=auth".to_owned(),
            }
        );
        forwarded!(
            RefreshAuth,
            "refresh_auth",
            RefreshAuthRequest {
                connection_id: 59,
                auth: None,
            }
        );
        forwarded!(
            SetAttribute,
            "set_statement_attribute",
            SetAttributeRequest {
                scope: AttributeScope::Statement as i32,
                connection_id: 60,
                statement_id: 61,
                attribute: 62,
                value: Some(set_attribute_request::Value::Integer(63)),
            }
        );
        forwarded!(
            GetAttribute,
            "get_statement_attribute",
            GetAttributeRequest {
                scope: AttributeScope::Statement as i32,
                connection_id: 64,
                statement_id: 65,
                attribute: 66,
            }
        );
        forwarded!(
            SetAttribute,
            "set_connection_attribute",
            SetAttributeRequest {
                scope: AttributeScope::Connection as i32,
                connection_id: 86,
                statement_id: 0,
                attribute: 87,
                value: Some(set_attribute_request::Value::Text("connection".to_owned())),
            }
        );
        forwarded!(
            GetAttribute,
            "get_connection_attribute",
            GetAttributeRequest {
                scope: AttributeScope::Connection as i32,
                connection_id: 88,
                statement_id: 0,
                attribute: 89,
            }
        );
        forwarded!(
            FreeStmt,
            "free_stmt",
            FreeStmtRequest {
                connection_id: 67,
                statement_id: 68,
            }
        );
        forwarded!(
            FreeCursor,
            "free_cursor",
            FreeCursorRequest {
                connection_id: 69,
                statement_id: 70,
            }
        );
        forwarded!(
            MoreResults,
            "more_results",
            MoreResultsRequest {
                connection_id: 71,
                statement_id: 72,
                max_rows: 73,
                max_bytes: 74,
            }
        );
        forwarded!(
            SetPos,
            "set_pos",
            SetPosRequest {
                connection_id: 75,
                statement_id: 76,
                row_number: 77,
                ..SetPosRequest::default()
            }
        );
        forwarded!(
            Enumerate,
            "enumerate",
            EnumerateRequest {
                connection_id: 78,
                scope: 1,
                max_items: 79,
            }
        );
        forwarded!(
            GetTypeInfo,
            "get_type_info",
            GetTypeInfoRequest {
                connection_id: 80,
                statement_id: 81,
                data_type: 82,
                max_rows: 83,
                max_bytes: 84,
            }
        );
        forwarded!(
            EndTran,
            "end_tran",
            EndTranRequest {
                connection_id: 85,
                operation: 1,
            }
        );
    }

    #[test]
    fn router_rejects_unsupported_protocol_version_with_08001_and_close() {
        let (mut router, handle) = build_full_router(default_capabilities());
        let request = Request {
            protocol_version: 2,
            request_id: 5,
            body: Some(request::Body::Hello(HelloRequest::default())),
        };
        let reply = router.call(request, CancelToken::default());
        assert!(reply.close);
        let response = operation(&reply.response);
        assert_eq!(
            response,
            &OperationResponse {
                success: false,
                sql_state: "08001".to_owned(),
                error_message: "unsupported protocol version".to_owned(),
                status: OperationStatus::Error as i32,
                ..OperationResponse::default()
            }
        );
        assert!(handle.entries().is_empty());
    }

    #[test]
    fn router_rejects_missing_body_with_08001_and_close() {
        let (mut router, handle) = build_full_router(default_capabilities());
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 6,
            body: None,
        };
        let reply = router.call(request, CancelToken::default());
        assert!(reply.close);
        let response = operation(&reply.response);
        assert_eq!(
            response,
            &OperationResponse {
                success: false,
                sql_state: "08001".to_owned(),
                error_message: "request had no body".to_owned(),
                status: OperationStatus::Error as i32,
                ..OperationResponse::default()
            }
        );
        assert!(handle.entries().is_empty());
    }

    #[test]
    fn router_hello_maps_capabilities_and_registered_optional_capabilities() {
        let mut capabilities = default_capabilities();
        capabilities.implementation = "impl-hello".to_owned();
        capabilities.unimplemented_functions = vec!["DeclaredGap".to_owned()];
        capabilities.supports_cancel = true;
        capabilities.supports_auth_material = false;
        capabilities.supports_static_cursor = true;
        capabilities.supports_bookmarks = false;
        capabilities.supports_output_parameters = true;
        capabilities.supports_integrated_auth = false;
        capabilities.supports_certificate_auth = true;
        capabilities.supports_wide_decimal = false;
        capabilities.supports_raw_sql = true;
        capabilities.supports_txn_capable = false;
        capabilities.supports_get_info_advertisement = true;
        let advertised_value = GetInfoValue {
            info_type: 47,
            value: Some(get_info_value::Value::Text("hello-user".to_owned())),
        };
        capabilities.get_info_values = vec![advertised_value.clone()];
        capabilities.supports_parameter_arrays = false;
        capabilities.supports_user_name = true;
        let (mut router, _handle) = build_full_router(capabilities);
        let reply = router.call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        assert!(!reply.close);
        let hello = hello_response(&reply.response);
        assert_eq!(hello.version, 1);
        assert_eq!(hello.implementation, "impl-hello");
        assert_eq!(
            hello.unimplemented_functions,
            vec!["DeclaredGap".to_owned()]
        );
        assert!(hello.supports_cancel);
        assert!(!hello.supports_auth_material);
        assert!(hello.supports_auth_config);
        assert!(hello.supports_static_cursor);
        assert!(hello.supports_auth_refresh);
        assert!(hello.supports_output_parameters);
        assert!(!hello.supports_integrated_auth);
        assert!(!hello.supports_bookmarks);
        assert!(hello.supports_set_pos);
        assert!(hello.supports_bulk_operations);
        assert!(!hello.supports_browse_connect);
        assert!(hello.supports_certificate_auth);
        assert!(hello.supports_enumeration);
        assert!(!hello.supports_wide_decimal);
        assert!(hello.supports_raw_sql);
        assert!(hello.supports_type_info);
        assert!(!hello.supports_txn_capable);
        assert!(hello.supports_get_info_advertisement);
        assert_eq!(hello.get_info_values, vec![advertised_value]);
        assert!(!hello.supports_parameter_arrays);
        assert!(hello.supports_transactions);
        assert!(hello.supports_user_name);

        let mut opposite = default_capabilities();
        opposite.implementation = "impl-opposite".to_owned();
        opposite.supports_cancel = false;
        opposite.supports_auth_material = true;
        opposite.supports_static_cursor = false;
        opposite.supports_bookmarks = true;
        opposite.supports_output_parameters = false;
        opposite.supports_integrated_auth = true;
        opposite.supports_certificate_auth = false;
        opposite.supports_wide_decimal = true;
        opposite.supports_raw_sql = false;
        opposite.supports_txn_capable = true;
        opposite.supports_get_info_advertisement = false;
        opposite.get_info_values = vec![GetInfoValue {
            info_type: 5,
            value: Some(get_info_value::Value::Number(9)),
        }];
        opposite.supports_parameter_arrays = true;
        opposite.supports_user_name = false;
        let (mut router, _handle) = build_required_router(opposite.clone(), 0);
        let reply = router.call(
            request(2, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        let hello = hello_response(&reply.response);
        assert_eq!(hello.version, 1);
        assert_eq!(hello.implementation, "impl-opposite");
        assert!(!hello.supports_cancel);
        assert!(hello.supports_auth_material);
        assert!(!hello.supports_auth_config);
        assert!(!hello.supports_static_cursor);
        assert!(!hello.supports_auth_refresh);
        assert!(!hello.supports_output_parameters);
        assert!(hello.supports_integrated_auth);
        assert!(hello.supports_bookmarks);
        assert!(!hello.supports_set_pos);
        assert!(!hello.supports_certificate_auth);
        assert!(!hello.supports_enumeration);
        assert!(hello.supports_wide_decimal);
        assert!(!hello.supports_raw_sql);
        assert!(!hello.supports_type_info);
        assert!(hello.supports_txn_capable);
        assert!(!hello.supports_get_info_advertisement);
        assert_eq!(hello.get_info_values, opposite.get_info_values);
        assert!(hello.supports_parameter_arrays);
        assert!(!hello.supports_transactions);
        assert!(!hello.supports_user_name);
    }

    #[test]
    fn router_hello_derives_absent_capabilities_and_unimplemented_functions() {
        let mut capabilities = default_capabilities();
        capabilities.unimplemented_functions = vec![
            "CustomFirst".to_owned(),
            "SQLTables".to_owned(),
            "CustomSecond".to_owned(),
            "SQLGetInfo".to_owned(),
            "CustomFirst".to_owned(),
        ];
        let (mut router, _handle) = build_required_router(capabilities, 0);
        let reply = router.call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        let hello = hello_response(&reply.response);
        assert!(!hello.supports_auth_config);
        assert!(!hello.supports_auth_refresh);
        assert!(!hello.supports_set_pos);
        assert!(!hello.supports_bulk_operations);
        assert!(!hello.supports_browse_connect);
        assert!(!hello.supports_enumeration);
        assert!(!hello.supports_type_info);
        assert!(!hello.supports_transactions);
        assert_eq!(
            hello.unimplemented_functions,
            vec![
                "CustomFirst",
                "SQLTables",
                "CustomSecond",
                "SQLGetInfo",
                "SQLColumns",
                "SQLPrimaryKeys",
                "SQLForeignKeys",
                "SQLStatistics",
                "SQLProcedures",
                "SQLProcedureColumns",
                "SQLTablePrivileges",
                "SQLColumnPrivileges",
                "SQLSpecialColumns",
                "SQLSetStmtAttr",
                "SQLGetStmtAttr",
                "SQLSetConnectAttr",
                "SQLGetConnectAttr",
                "SQLSetPos",
                "SQLBulkOperations",
            ]
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn router_absent_optional_capability_answers_hyc00_in_matching_shape() {
        let (mut router, _handle) = build_required_router(default_capabilities(), 0);
        let operations = [
            (
                request::Body::GetTables(GetTablesRequest::default()),
                "get_tables",
            ),
            (
                request::Body::GetColumns(GetColumnsRequest::default()),
                "get_columns",
            ),
            (
                request::Body::GetPrimaryKeys(GetPrimaryKeysRequest::default()),
                "get_primary_keys",
            ),
            (
                request::Body::GetForeignKeys(GetForeignKeysRequest::default()),
                "get_foreign_keys",
            ),
            (
                request::Body::GetStatistics(GetStatisticsRequest::default()),
                "get_statistics",
            ),
            (
                request::Body::GetProcedures(GetProceduresRequest::default()),
                "get_procedures",
            ),
            (
                request::Body::GetProcedureColumns(GetProcedureColumnsRequest::default()),
                "get_procedure_columns",
            ),
            (
                request::Body::GetTablePrivileges(GetTablePrivilegesRequest::default()),
                "get_table_privileges",
            ),
            (
                request::Body::GetColumnPrivileges(GetColumnPrivilegesRequest::default()),
                "get_column_privileges",
            ),
            (
                request::Body::GetSpecialColumns(GetSpecialColumnsRequest::default()),
                "get_special_columns",
            ),
            (request::Body::SetPos(SetPosRequest::default()), "set_pos"),
            (request::Body::Bulk(BulkRequest::default()), "bulk"),
            (
                request::Body::GetTypeInfo(GetTypeInfoRequest::default()),
                "get_type_info",
            ),
            (
                request::Body::EndTran(EndTranRequest::default()),
                "end_tran",
            ),
        ];
        for (body, operation_name) in operations {
            let reply = router.call(request(1, body), CancelToken::default());
            assert!(!reply.close);
            assert_eq!(
                operation(&reply.response),
                &OperationResponse {
                    success: false,
                    sql_state: "HYC00".to_owned(),
                    error_message: format!("the sidecar does not support {operation_name}"),
                    status: OperationStatus::Error as i32,
                    ..OperationResponse::default()
                }
            );
        }

        let reply = router.call(
            request(2, request::Body::GetInfo(GetInfoRequest::default())),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            get_info_response(&reply.response),
            &GetInfoResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support get_info".to_owned(),
                value: None,
                diagnostics: Vec::new(),
            }
        );

        let reply = router.call(
            request(
                3,
                request::Body::SetAttribute(SetAttributeRequest {
                    scope: AttributeScope::Statement as i32,
                    ..SetAttributeRequest::default()
                }),
            ),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            attribute_response(&reply.response),
            &AttributeResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support set_attribute".to_owned(),
                status: OperationStatus::Error as i32,
                value: None,
                diagnostics: Vec::new(),
            }
        );

        let reply = router.call(
            request(
                4,
                request::Body::GetAttribute(GetAttributeRequest {
                    scope: AttributeScope::Connection as i32,
                    ..GetAttributeRequest::default()
                }),
            ),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            attribute_response(&reply.response),
            &AttributeResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support get_attribute".to_owned(),
                status: OperationStatus::Error as i32,
                value: None,
                diagnostics: Vec::new(),
            }
        );

        let reply = router.call(
            request(5, request::Body::RefreshAuth(RefreshAuthRequest::default())),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            refresh_auth_response(&reply.response),
            &RefreshAuthResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support refresh_auth".to_owned(),
                diagnostics: Vec::new(),
            }
        );

        let reply = router.call(
            request(6, request::Body::AuthConfig(AuthConfigRequest::default())),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            auth_config_response(&reply.response),
            &AuthConfigResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support auth_config".to_owned(),
                ..AuthConfigResponse::default()
            }
        );
    }

    #[test]
    fn router_absent_enumeration_answers_not_supported_without_hyc00() {
        let (mut router, _handle) = build_required_router(default_capabilities(), 0);
        let reply = router.call(
            request(1, request::Body::Enumerate(EnumerateRequest::default())),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            enumerate_response(&reply.response),
            &EnumerateResponse::default()
        );
    }

    #[test]
    fn router_auth_config_and_refresh_auth_call_registered_backends() {
        let (mut router, handle) = build_full_router(default_capabilities());
        handle.clear();
        let config_request = AuthConfigRequest {
            connection_id: 5,
            connection_string: "DSN=config".to_owned(),
        };
        let expected_entry = format!("auth_config:{config_request:?}");
        let reply = router.call(
            request(1, request::Body::AuthConfig(config_request)),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            auth_config_response(&reply.response),
            &recorded_auth_config()
        );
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );

        handle.clear();
        let refresh_request = RefreshAuthRequest {
            connection_id: 6,
            auth: None,
        };
        let expected_entry = format!("refresh_auth:{refresh_request:?}");
        let reply = router.call(
            request(2, request::Body::RefreshAuth(refresh_request)),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(
            refresh_auth_response(&reply.response),
            &recorded_refresh_auth()
        );
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );
    }

    #[test]
    fn router_enumerate_calls_registered_backend() {
        let (mut router, handle) = build_full_router(default_capabilities());
        handle.clear();
        let enumerate_request = EnumerateRequest {
            connection_id: 8,
            scope: 1,
            max_items: 12,
        };
        let expected_entry = format!("enumerate:{enumerate_request:?}");
        let reply = router.call(
            request(1, request::Body::Enumerate(enumerate_request)),
            CancelToken::default(),
        );
        assert!(!reply.close);
        assert_eq!(enumerate_response(&reply.response), &recorded_enumerate());
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );
    }

    #[test]
    fn router_free_env_replies_success_with_close_and_calls_free_env() {
        let (mut router, handle) = build_required_router(default_capabilities(), 0);
        handle.clear();
        let reply = router.call(
            request(1, request::Body::FreeEnv(Default::default())),
            CancelToken::default(),
        );
        assert!(reply.close);
        assert_eq!(
            operation(&reply.response),
            &OperationResponse {
                success: true,
                status: OperationStatus::Success as i32,
                ..OperationResponse::default()
            }
        );
        assert_eq!(handle.free_env_calls(), 1);
        assert_eq!(handle.entries(), vec!["free_env".to_owned()]);
    }

    #[test]
    fn router_close_and_free_env_are_idempotent() {
        let (mut router, handle) = build_required_router(default_capabilities(), 0);
        handle.clear();
        for _ in 0..2 {
            let reply = router.call(
                request(1, request::Body::FreeEnv(Default::default())),
                CancelToken::default(),
            );
            assert!(reply.close);
            assert_eq!(
                operation(&reply.response),
                &OperationResponse {
                    success: true,
                    status: OperationStatus::Success as i32,
                    ..OperationResponse::default()
                }
            );
        }
        SessionHandler::close(&mut router);
        SessionHandler::close(&mut router);
        assert_eq!(handle.free_env_calls(), 4);
        assert!(handle.released());
        assert_eq!(
            handle.entries(),
            vec![
                "free_env".to_owned(),
                "free_env".to_owned(),
                "free_env".to_owned(),
                "free_env".to_owned()
            ]
        );
    }

    #[test]
    fn router_direct_call_cancel_refusal_ignores_supports_cancel() {
        for supports_cancel in [false, true] {
            let mut capabilities = default_capabilities();
            capabilities.supports_cancel = supports_cancel;
            let (mut router, handle) = build_required_router(capabilities, 0);
            handle.clear();
            let reply = router.call(
                request(
                    1,
                    request::Body::Cancel(flex_odbc_proto::CancelRequest {
                        target_request_id: 77,
                    }),
                ),
                CancelToken::default(),
            );
            assert!(!reply.close);
            assert_eq!(
                cancel_response(&reply.response),
                &CancelResponse {
                    target_request_id: 77,
                    accepted: false,
                    success: false,
                    sql_state: "HYC00".to_owned(),
                    error_message: "the sidecar does not support cancellation".to_owned(),
                    diagnostics: Vec::new(),
                }
            );
            assert!(handle.entries().is_empty());
        }
    }

    #[test]
    fn router_attribute_scope_is_validated_before_absent_attribute_backend() {
        let (mut router, handle) = build_required_router(default_capabilities(), 0);
        handle.clear();
        for scope in [AttributeScope::Unspecified as i32, 99] {
            let reply = router.call(
                request(
                    1,
                    request::Body::SetAttribute(SetAttributeRequest {
                        scope,
                        connection_id: 3,
                        statement_id: 4,
                        attribute: 5,
                        value: None,
                    }),
                ),
                CancelToken::default(),
            );
            assert!(!reply.close);
            assert_eq!(
                attribute_response(&reply.response),
                &AttributeResponse {
                    success: false,
                    sql_state: "HY092".to_owned(),
                    error_message: "unsupported attribute scope".to_owned(),
                    status: OperationStatus::Error as i32,
                    value: None,
                    diagnostics: Vec::new(),
                }
            );
            let reply = router.call(
                request(
                    2,
                    request::Body::GetAttribute(GetAttributeRequest {
                        scope,
                        connection_id: 3,
                        statement_id: 4,
                        attribute: 5,
                    }),
                ),
                CancelToken::default(),
            );
            assert!(!reply.close);
            assert_eq!(
                attribute_response(&reply.response),
                &AttributeResponse {
                    success: false,
                    sql_state: "HY092".to_owned(),
                    error_message: "unsupported attribute scope".to_owned(),
                    status: OperationStatus::Error as i32,
                    value: None,
                    diagnostics: Vec::new(),
                }
            );
        }
        for (body, operation_name) in [
            (
                request::Body::SetAttribute(SetAttributeRequest {
                    scope: AttributeScope::Statement as i32,
                    ..SetAttributeRequest::default()
                }),
                "set_attribute",
            ),
            (
                request::Body::GetAttribute(GetAttributeRequest {
                    scope: AttributeScope::Connection as i32,
                    ..GetAttributeRequest::default()
                }),
                "get_attribute",
            ),
        ] {
            let reply = router.call(request(3, body), CancelToken::default());
            assert_eq!(
                attribute_response(&reply.response),
                &AttributeResponse {
                    success: false,
                    sql_state: "HYC00".to_owned(),
                    error_message: format!("the sidecar does not support {operation_name}"),
                    status: OperationStatus::Error as i32,
                    value: None,
                    diagnostics: Vec::new(),
                }
            );
        }
        assert!(handle.entries().is_empty());

        let (mut full_router, full_handle) = build_full_router(default_capabilities());
        full_handle.clear();
        let reply = full_router.call(
            request(
                4,
                request::Body::GetAttribute(GetAttributeRequest {
                    scope: 99,
                    connection_id: 3,
                    statement_id: 4,
                    attribute: 5,
                }),
            ),
            CancelToken::default(),
        );
        assert_eq!(
            attribute_response(&reply.response),
            &AttributeResponse {
                success: false,
                sql_state: "HY092".to_owned(),
                error_message: "unsupported attribute scope".to_owned(),
                status: OperationStatus::Error as i32,
                value: None,
                diagnostics: Vec::new(),
            }
        );
        assert!(full_handle.entries().is_empty());
    }

    #[test]
    fn router_passes_cancel_token_to_scanning_methods() {
        let (mut router, handle) = build_full_router(default_capabilities());
        handle.clear();
        let bodies: Vec<(&str, request::Body)> = vec![
            ("prepare", request::Body::Prepare(PrepareRequest::default())),
            ("execute", request::Body::Execute(ExecuteRequest::default())),
            (
                "exec_direct",
                request::Body::ExecDirect(ExecDirectRequest::default()),
            ),
            ("fetch", request::Body::Fetch(FetchRequest::default())),
            (
                "more_results",
                request::Body::MoreResults(MoreResultsRequest::default()),
            ),
            (
                "get_tables",
                request::Body::GetTables(GetTablesRequest::default()),
            ),
            (
                "get_columns",
                request::Body::GetColumns(GetColumnsRequest::default()),
            ),
            (
                "get_primary_keys",
                request::Body::GetPrimaryKeys(GetPrimaryKeysRequest::default()),
            ),
            (
                "get_foreign_keys",
                request::Body::GetForeignKeys(GetForeignKeysRequest::default()),
            ),
            (
                "get_statistics",
                request::Body::GetStatistics(GetStatisticsRequest::default()),
            ),
            (
                "get_procedures",
                request::Body::GetProcedures(GetProceduresRequest::default()),
            ),
            (
                "get_procedure_columns",
                request::Body::GetProcedureColumns(GetProcedureColumnsRequest::default()),
            ),
            (
                "get_table_privileges",
                request::Body::GetTablePrivileges(GetTablePrivilegesRequest::default()),
            ),
            (
                "get_column_privileges",
                request::Body::GetColumnPrivileges(GetColumnPrivilegesRequest::default()),
            ),
            (
                "get_special_columns",
                request::Body::GetSpecialColumns(GetSpecialColumnsRequest::default()),
            ),
            (
                "get_type_info",
                request::Body::GetTypeInfo(GetTypeInfoRequest::default()),
            ),
        ];
        for (method, body) in bodies {
            handle.clear_cancels();
            let token = CancelToken::default();
            token.cancel();
            let _ = router.call(request(1, body), token);
            assert_eq!(
                handle.cancel_entries(),
                vec![(method.to_owned(), true)],
                "method {method}"
            );
        }
        handle.clear_cancels();
        let _ = router.call(
            request(2, request::Body::Prepare(PrepareRequest::default())),
            CancelToken::default(),
        );
        assert_eq!(handle.cancel_entries(), vec![("prepare".to_owned(), false)]);
    }

    #[test]
    fn router_connected_count_delegates_to_connection_backend() {
        let (router, _handle) = build_required_router(default_capabilities(), 3);
        assert_eq!(router.connected_count(), 3);
        let (router, _handle) = build_required_router(default_capabilities(), 0);
        assert_eq!(router.connected_count(), 0);
    }

    #[test]
    fn router_connected_count_keeps_connected_idle_watcher_alive() {
        let idle = Duration::from_millis(1);
        let connected = Duration::from_secs(3600);

        let (router, _handle) = build_required_router(default_capabilities(), 1);
        let slot = Arc::new(SessionSlot::new(Box::new(router)));
        let outcome = slot.run_call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        assert!(matches!(outcome, crate::session::CallOutcome::Reply(_)));
        assert_eq!(slot.connected_count(), 1);
        std::thread::sleep(Duration::from_millis(10));
        assert!(
            !slot.begin_idle_close(idle, connected),
            "a connected session must use the connected idle timeout"
        );

        let (router, _handle) = build_required_router(default_capabilities(), 0);
        let slot = Arc::new(SessionSlot::new(Box::new(router)));
        let outcome = slot.run_call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        assert!(matches!(outcome, crate::session::CallOutcome::Reply(_)));
        assert_eq!(slot.connected_count(), 0);
        std::thread::sleep(Duration::from_millis(10));
        assert!(
            slot.begin_idle_close(idle, connected),
            "an idle session must close at the idle timeout"
        );
    }

    #[test]
    fn router_missing_required_capability_names_the_slot() {
        let backend = || Shared::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let error = RouterBuilder::new(default_capabilities())
            .build()
            .err()
            .expect("environment is required");
        assert_eq!(error, RouterError::MissingCapability("environment"));
        assert_eq!(
            error.to_string(),
            "missing required capability: environment"
        );

        let error = RouterBuilder::new(default_capabilities())
            .environment(backend())
            .build()
            .err()
            .expect("connection is required");
        assert_eq!(error, RouterError::MissingCapability("connection"));
        assert_eq!(error.to_string(), "missing required capability: connection");

        let error = RouterBuilder::new(default_capabilities())
            .environment(backend())
            .connection(backend())
            .build()
            .err()
            .expect("statement is required");
        assert_eq!(error, RouterError::MissingCapability("statement"));
        assert_eq!(error.to_string(), "missing required capability: statement");

        let router = RouterBuilder::new(default_capabilities())
            .environment(backend())
            .connection(backend())
            .statement(backend())
            .build();
        assert!(router.is_ok());
    }

    #[test]
    fn capability_traits_are_object_safe() {
        let _environment: Box<dyn EnvironmentBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _connection: Box<dyn ConnectionBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _statement: Box<dyn StatementBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _catalog: Box<dyn CatalogBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _attribute: Box<dyn AttributeBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _info: Box<dyn InfoBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _set_pos: Box<dyn SetPosBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _auth_refresh: Box<dyn AuthRefreshBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _enumeration: Box<dyn EnumerationBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _auth_config: Box<dyn AuthConfigBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _type_info: Box<dyn TypeInfoBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
        let _end_tran: Box<dyn EndTranBackend> =
            Box::new(RecordingBackend::new(RecordingHandle::default(), 0));
    }

    struct CounterBackend {
        count: usize,
    }

    impl EnvironmentBackend for CounterBackend {
        fn alloc_env(&mut self) -> OperationResponse {
            self.count += 1;
            OperationResponse {
                success: true,
                connection_id: self.count as u64,
                ..OperationResponse::default()
            }
        }

        fn free_env(&mut self) {}

        fn set_env_attr(&mut self, _request: SetEnvAttrRequest) -> OperationResponse {
            OperationResponse::default()
        }
    }

    #[test]
    fn shared_backend_shares_state_across_clones() {
        let shared = Shared::new(CounterBackend { count: 0 });
        let mut first = shared.clone();
        let mut second = shared;
        let first_reply = EnvironmentBackend::alloc_env(&mut first);
        let second_reply = EnvironmentBackend::alloc_env(&mut second);
        assert_eq!(first_reply.connection_id, 1);
        assert_eq!(second_reply.connection_id, 2);
    }

    macro_rules! delegated {
        ($handle:expr, $method:literal, $call:expr) => {{
            $handle.clear();
            let reply = $call;
            let entries = $handle.entries();
            assert_eq!(entries.len(), 1, "method {} entries {:?}", $method, entries);
            assert!(
                entry_is(&entries[0], $method),
                "expected {}, got {}",
                $method,
                entries[0]
            );
            reply
        }};
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn shared_backend_delegates_every_capability_trait() {
        let handle = RecordingHandle::default();
        let mut shared = Shared::new(RecordingBackend::new(handle.clone(), 4));

        let reply = delegated!(
            handle,
            "alloc_env",
            EnvironmentBackend::alloc_env(&mut shared)
        );
        assert_eq!(reply, recorded_operation());
        delegated!(
            handle,
            "free_env",
            EnvironmentBackend::free_env(&mut shared)
        );
        let reply = delegated!(
            handle,
            "set_env_attr",
            EnvironmentBackend::set_env_attr(&mut shared, SetEnvAttrRequest::default())
        );
        assert_eq!(reply, recorded_operation());

        let reply = delegated!(
            handle,
            "alloc_connect",
            ConnectionBackend::alloc_connect(&mut shared)
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "connect",
            ConnectionBackend::connect(&mut shared, ConnectRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "disconnect",
            ConnectionBackend::disconnect(&mut shared, DisconnectRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "free_connect",
            ConnectionBackend::free_connect(&mut shared, FreeConnectRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        assert_eq!(
            delegated!(
                handle,
                "connected_count",
                ConnectionBackend::connected_count(&shared)
            ),
            4
        );

        let reply = delegated!(
            handle,
            "prepare",
            StatementBackend::prepare(
                &mut shared,
                PrepareRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "execute",
            StatementBackend::execute(
                &mut shared,
                ExecuteRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "exec_direct",
            StatementBackend::exec_direct(
                &mut shared,
                ExecDirectRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "fetch",
            StatementBackend::fetch(
                &mut shared,
                FetchRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "free_stmt",
            StatementBackend::free_stmt(&mut shared, FreeStmtRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "free_cursor",
            StatementBackend::free_cursor(&mut shared, FreeCursorRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "more_results",
            StatementBackend::more_results(
                &mut shared,
                MoreResultsRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "describe_param",
            StatementBackend::describe_param(&mut shared, DescribeParamRequest::default())
        );
        assert!(reply.success);

        let reply = delegated!(
            handle,
            "get_tables",
            CatalogBackend::get_tables(
                &mut shared,
                GetTablesRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_columns",
            CatalogBackend::get_columns(
                &mut shared,
                GetColumnsRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_primary_keys",
            CatalogBackend::get_primary_keys(
                &mut shared,
                GetPrimaryKeysRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_foreign_keys",
            CatalogBackend::get_foreign_keys(
                &mut shared,
                GetForeignKeysRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_statistics",
            CatalogBackend::get_statistics(
                &mut shared,
                GetStatisticsRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_procedures",
            CatalogBackend::get_procedures(
                &mut shared,
                GetProceduresRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_procedure_columns",
            CatalogBackend::get_procedure_columns(
                &mut shared,
                GetProcedureColumnsRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_table_privileges",
            CatalogBackend::get_table_privileges(
                &mut shared,
                GetTablePrivilegesRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_column_privileges",
            CatalogBackend::get_column_privileges(
                &mut shared,
                GetColumnPrivilegesRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "get_special_columns",
            CatalogBackend::get_special_columns(
                &mut shared,
                GetSpecialColumnsRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());

        let reply = delegated!(
            handle,
            "set_statement_attribute",
            AttributeBackend::set_statement_attribute(&mut shared, SetAttributeRequest::default())
        );
        assert_eq!(reply, recorded_attribute());
        let reply = delegated!(
            handle,
            "get_statement_attribute",
            AttributeBackend::get_statement_attribute(&mut shared, GetAttributeRequest::default())
        );
        assert_eq!(reply, recorded_attribute());
        let reply = delegated!(
            handle,
            "set_connection_attribute",
            AttributeBackend::set_connection_attribute(&mut shared, SetAttributeRequest::default())
        );
        assert_eq!(reply, recorded_attribute());
        let reply = delegated!(
            handle,
            "get_connection_attribute",
            AttributeBackend::get_connection_attribute(&mut shared, GetAttributeRequest::default())
        );
        assert_eq!(reply, recorded_attribute());

        let reply = delegated!(
            handle,
            "get_info",
            InfoBackend::get_info(&mut shared, GetInfoRequest::default())
        );
        assert!(reply.success);
        let reply = delegated!(
            handle,
            "set_pos",
            SetPosBackend::set_pos(&mut shared, SetPosRequest::default())
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "refresh_auth",
            AuthRefreshBackend::refresh_auth(&mut shared, RefreshAuthRequest::default())
        );
        assert_eq!(reply, recorded_refresh_auth());
        let reply = delegated!(
            handle,
            "enumerate",
            EnumerationBackend::enumerate(&mut shared, EnumerateRequest::default())
        );
        assert_eq!(reply, recorded_enumerate());
        let reply = delegated!(
            handle,
            "auth_config",
            AuthConfigBackend::auth_config(&mut shared, AuthConfigRequest::default())
        );
        assert_eq!(reply, recorded_auth_config());
        let reply = delegated!(
            handle,
            "get_type_info",
            TypeInfoBackend::get_type_info(
                &mut shared,
                GetTypeInfoRequest::default(),
                &CancelToken::default()
            )
        );
        assert_eq!(reply, recorded_operation());
        let reply = delegated!(
            handle,
            "end_tran",
            EndTranBackend::end_tran(&mut shared, EndTranRequest::default())
        );
        assert_eq!(reply, recorded_operation());
    }

    struct PoisonBackend {
        value: i64,
    }

    impl EnvironmentBackend for PoisonBackend {
        fn alloc_env(&mut self) -> OperationResponse {
            OperationResponse {
                success: true,
                connection_id: self.value as u64,
                ..OperationResponse::default()
            }
        }

        fn free_env(&mut self) {}

        fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse {
            assert_ne!(request.attribute, 999, "poison the mutex");
            self.value = request.value;
            OperationResponse::default()
        }
    }

    #[test]
    fn shared_backend_recovers_from_poisoning() {
        let mut shared = Shared::new(PoisonBackend { value: 0 });
        let _ = EnvironmentBackend::set_env_attr(
            &mut shared,
            SetEnvAttrRequest {
                attribute: 1,
                value: 42,
            },
        );
        let poisoned = catch_unwind(AssertUnwindSafe(|| {
            let _ = EnvironmentBackend::set_env_attr(
                &mut shared,
                SetEnvAttrRequest {
                    attribute: 999,
                    value: 0,
                },
            );
        }));
        assert!(poisoned.is_err(), "the backend call must panic");
        assert!(shared.0.is_poisoned(), "the mutex must be poisoned");
        let reply = EnvironmentBackend::alloc_env(&mut shared);
        assert!(reply.success);
        assert_eq!(reply.connection_id, 42);
    }

    type ProbeFn = Box<dyn FnMut() -> bool + Send>;

    struct ProbeBackend {
        probe: Arc<Mutex<Option<ProbeFn>>>,
        observed_locked: Arc<AtomicBool>,
    }

    impl EnvironmentBackend for ProbeBackend {
        fn alloc_env(&mut self) -> OperationResponse {
            OperationResponse::default()
        }

        fn free_env(&mut self) {}

        fn set_env_attr(&mut self, _request: SetEnvAttrRequest) -> OperationResponse {
            let mut probe = self
                .probe
                .lock()
                .expect("the probe slot lock")
                .take()
                .expect("the probe is installed");
            let locked = probe();
            self.observed_locked.store(locked, Ordering::SeqCst);
            *self.probe.lock().expect("the probe slot lock") = Some(probe);
            OperationResponse::default()
        }
    }

    #[test]
    fn shared_backend_is_not_reentrant() {
        let observed = Arc::new(AtomicBool::new(false));
        let slot: Arc<Mutex<Option<ProbeFn>>> = Arc::new(Mutex::new(None));
        let mut shared = Shared::new(ProbeBackend {
            probe: Arc::clone(&slot),
            observed_locked: Arc::clone(&observed),
        });
        let probe_shared = shared.clone();
        *slot.lock().expect("the probe slot lock") =
            Some(Box::new(move || probe_shared.0.try_lock().is_err()));
        let _ = EnvironmentBackend::set_env_attr(&mut shared, SetEnvAttrRequest::default());
        assert!(
            observed.load(Ordering::SeqCst),
            "the probe must observe the held lock"
        );
        assert!(
            shared.0.try_lock().is_ok(),
            "the lock must be released after the call"
        );
    }

    #[test]
    fn router_session_factory_wraps_router_constructor() {
        fn assert_session_factory<F: SessionFactory<Session = Router>>(_factory: &F) {}

        let factory = RouterSessionFactory::new(|| {
            let (router, _handle) = build_required_router(default_capabilities(), 0);
            Ok(router)
        });
        assert_session_factory(&factory);
        let mut router: Router = SessionFactory::create(&factory).expect("the router builds");
        let reply = router.call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        assert_eq!(hello_response(&reply.response).version, 1);

        let failing =
            RouterSessionFactory::new(|| Err(RouterError::MissingCapability("environment")));
        let error = SessionFactory::create(&failing)
            .err()
            .expect("the constructor error maps");
        assert_eq!(error, "missing required capability: environment");
    }

    #[test]
    fn router_implements_session_handler_compatibility_adapter() {
        let (router, _handle) = build_required_router(default_capabilities(), 0);
        let mut boxed: Box<dyn SessionHandler> = Box::new(router);
        let reply = boxed.call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        assert_eq!(hello_response(&reply.response).version, 1);

        let pki = crate::test_support::TestPki::generate();
        let config = crate::config::ServerConfig {
            bind: "127.0.0.1:0".parse().expect("loopback address"),
            tls: pki.server,
            token: Some(crate::config::AuthToken::new("router-compat-token")),
            idle_timeout: Duration::ZERO,
            principal: "sidecar".to_owned(),
            policy: None,
            advertise_cancel: true,
            max_connections: crate::config::DEFAULT_MAX_CONNECTIONS,
            max_concurrent_streams: crate::config::DEFAULT_MAX_CONCURRENT_STREAMS,
            concurrency_limit_per_connection:
                crate::config::DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
            tcp_keepalive: crate::config::DEFAULT_TCP_KEEPALIVE,
            http2_keepalive_interval: crate::config::DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: crate::config::DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
            connected_idle_timeout: crate::config::DEFAULT_CONNECTED_IDLE_TIMEOUT,
            call_timeout: crate::config::DEFAULT_CALL_TIMEOUT,
        };
        let factory = RouterSessionFactory::new(|| {
            let (router, _handle) = build_required_router(default_capabilities(), 0);
            Ok(router)
        });
        let bound = crate::bind(config, factory).expect("bind accepts the router factory");
        assert_eq!(bound.local_addr().ip().to_string(), "127.0.0.1");
    }

    #[test]
    fn router_dispatch_match_is_exhaustive_without_wildcard() {
        let source = include_str!("router.rs");
        let marker = "match body {";
        let start = source.find(marker).expect("the dispatch match exists");
        let bytes = source.as_bytes();
        let mut depth = 0usize;
        let mut index = start;
        let mut end = None;
        while index < bytes.len() {
            match bytes[index] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(index + 1);
                        break;
                    }
                }
                _ => {}
            }
            index += 1;
        }
        let block = &source[start..end.expect("the dispatch match closes")];
        let variants = [
            "Hello",
            "AllocEnv",
            "FreeEnv",
            "SetEnvAttr",
            "AllocConnect",
            "Connect",
            "Disconnect",
            "FreeConnect",
            "Prepare",
            "Execute",
            "ExecDirect",
            "Fetch",
            "FreeStmt",
            "GetInfo",
            "GetTables",
            "GetColumns",
            "DescribeParam",
            "GetPrimaryKeys",
            "GetForeignKeys",
            "GetStatistics",
            "GetProcedures",
            "GetProcedureColumns",
            "GetTablePrivileges",
            "GetColumnPrivileges",
            "GetSpecialColumns",
            "AuthConfig",
            "RefreshAuth",
            "Cancel",
            "SetAttribute",
            "GetAttribute",
            "FreeCursor",
            "MoreResults",
            "SetPos",
            "Bulk",
            "Enumerate",
            "GetTypeInfo",
            "EndTran",
            "BrowseConnect",
        ];
        assert_eq!(variants.len(), 38);
        let total = block.matches("request::Body::").count();
        assert_eq!(total, 38, "expected exactly 38 request::Body arms");
        for variant in variants {
            let needle = format!("request::Body::{variant}");
            assert_eq!(
                block.matches(&needle).count(),
                1,
                "expected one arm for {variant}"
            );
        }
        assert!(
            !block.contains("_ =>"),
            "the dispatch must not contain a wildcard arm"
        );
    }

    #[test]
    fn router_dispatches_type_info_set_pos_and_end_tran_capabilities() {
        let (mut router, handle) = build_full_router(default_capabilities());
        let reply = router.call(
            request(1, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        let hello = hello_response(&reply.response);
        assert!(hello.supports_type_info);
        assert!(hello.supports_set_pos);
        assert!(hello.supports_bulk_operations);
        assert!(hello.supports_transactions);

        handle.clear();
        let type_info_request = GetTypeInfoRequest {
            connection_id: 1,
            statement_id: 2,
            data_type: 3,
            max_rows: 4,
            max_bytes: 5,
        };
        let expected_entry = format!("get_type_info:{type_info_request:?}");
        let reply = router.call(
            request(2, request::Body::GetTypeInfo(type_info_request)),
            CancelToken::default(),
        );
        assert_eq!(operation(&reply.response), &recorded_operation());
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );

        handle.clear();
        let set_pos_request = SetPosRequest {
            connection_id: 6,
            statement_id: 7,
            row_number: 8,
            ..SetPosRequest::default()
        };
        let expected_entry = format!("set_pos:{set_pos_request:?}");
        let reply = router.call(
            request(3, request::Body::SetPos(set_pos_request)),
            CancelToken::default(),
        );
        assert_eq!(operation(&reply.response), &recorded_operation());
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );

        handle.clear();
        let bulk_request = BulkRequest {
            connection_id: 10,
            statement_id: 11,
            ..BulkRequest::default()
        };
        let expected_entry = format!("bulk:{bulk_request:?}");
        let reply = router.call(
            request(4, request::Body::Bulk(bulk_request)),
            CancelToken::default(),
        );
        assert_eq!(operation(&reply.response), &recorded_operation());
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );

        handle.clear();
        let end_tran_request = EndTranRequest {
            connection_id: 9,
            operation: 1,
        };
        let expected_entry = format!("end_tran:{end_tran_request:?}");
        let reply = router.call(
            request(5, request::Body::EndTran(end_tran_request)),
            CancelToken::default(),
        );
        assert_eq!(operation(&reply.response), &recorded_operation());
        assert_eq!(
            handle.entries().last().map(String::as_str),
            Some(expected_entry.as_str())
        );

        let (mut absent, _handle) = build_required_router(default_capabilities(), 0);
        let reply = absent.call(
            request(6, request::Body::Hello(HelloRequest::default())),
            CancelToken::default(),
        );
        let hello = hello_response(&reply.response);
        assert!(!hello.supports_type_info);
        assert!(!hello.supports_set_pos);
        assert!(!hello.supports_bulk_operations);
        assert!(!hello.supports_transactions);
        for (body, operation_name) in [
            (
                request::Body::GetTypeInfo(GetTypeInfoRequest::default()),
                "get_type_info",
            ),
            (request::Body::SetPos(SetPosRequest::default()), "set_pos"),
            (request::Body::Bulk(BulkRequest::default()), "bulk"),
            (
                request::Body::EndTran(EndTranRequest::default()),
                "end_tran",
            ),
        ] {
            let reply = absent.call(request(6, body), CancelToken::default());
            assert_eq!(
                operation(&reply.response),
                &OperationResponse {
                    success: false,
                    sql_state: "HYC00".to_owned(),
                    error_message: format!("the sidecar does not support {operation_name}"),
                    status: OperationStatus::Error as i32,
                    ..OperationResponse::default()
                }
            );
        }
    }
}
