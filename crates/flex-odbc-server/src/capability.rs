//! The capability-split backend traits the typed router dispatches to.
//!
//! Every trait is object-safe and takes the typed proto request and response
//! messages. The router stores each backend as a boxed trait object; a backend
//! that implements several capabilities can be shared through
//! [`crate::Shared`].

use flex_odbc_proto::{
    AttributeResponse, AuthConfigRequest, AuthConfigResponse, BulkRequest, ConnectRequest,
    DescribeParamRequest,
    DescribeParamResponse, DisconnectRequest, EndTranRequest, EnumerateRequest, EnumerateResponse,
    ExecDirectRequest, ExecuteRequest, FetchRequest, FreeConnectRequest, FreeCursorRequest,
    FreeStmtRequest, GetAttributeRequest, GetColumnPrivilegesRequest, GetColumnsRequest,
    GetForeignKeysRequest, GetInfoRequest, GetInfoResponse, GetPrimaryKeysRequest,
    GetProcedureColumnsRequest, GetProceduresRequest, GetSpecialColumnsRequest,
    GetStatisticsRequest, GetTablePrivilegesRequest, GetTablesRequest, GetTypeInfoRequest,
    MoreResultsRequest, OperationResponse, PrepareRequest, RefreshAuthRequest, RefreshAuthResponse,
    SetAttributeRequest, SetEnvAttrRequest, SetPosRequest,
};

use crate::session::CancelToken;

/// Environment lifecycle and environment-attribute backend.
pub trait EnvironmentBackend: Send + 'static {
    /// Allocate the environment on the sidecar.
    fn alloc_env(&mut self) -> OperationResponse;
    /// Release the environment. Must be idempotent: the router calls it on a
    /// `free_env` request and again from `SessionHandler::close`.
    fn free_env(&mut self);
    /// Apply one `set_env_attr` request.
    fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse;
}

/// Connection lifecycle and connected-count backend.
pub trait ConnectionBackend: Send + 'static {
    /// Allocate one connection slot.
    fn alloc_connect(&mut self) -> OperationResponse;
    /// Connect one connection with the typed request.
    fn connect(&mut self, request: ConnectRequest) -> OperationResponse;
    /// Disconnect one connection.
    fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse;
    /// Free one connection slot.
    fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse;
    /// The number of connections currently connected, read without locking a
    /// handler across calls.
    fn connected_count(&self) -> usize;
}

/// Statement lifecycle, execution, fetching, and parameter description backend.
pub trait StatementBackend: Send + 'static {
    /// Prepare one statement.
    fn prepare(&mut self, request: PrepareRequest, cancel: &CancelToken) -> OperationResponse;
    /// Execute one prepared statement.
    fn execute(&mut self, request: ExecuteRequest, cancel: &CancelToken) -> OperationResponse;
    /// Prepare and execute one statement directly.
    fn exec_direct(
        &mut self,
        request: ExecDirectRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Fetch the next page of one statement's cursor.
    fn fetch(&mut self, request: FetchRequest, cancel: &CancelToken) -> OperationResponse;
    /// Free one statement slot.
    fn free_stmt(&mut self, request: FreeStmtRequest) -> OperationResponse;
    /// Release one statement's active cursor.
    fn free_cursor(&mut self, request: FreeCursorRequest) -> OperationResponse;
    /// Advance to the next result set of one statement's batch.
    fn more_results(
        &mut self,
        request: MoreResultsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Describe one parameter of a prepared statement.
    fn describe_param(&mut self, request: DescribeParamRequest) -> DescribeParamResponse;
}

/// Optional catalog function backend (`SQLTables` through `SQLSpecialColumns`).
pub trait CatalogBackend: Send + 'static {
    /// Answer `SQLTables`.
    fn get_tables(&mut self, request: GetTablesRequest, cancel: &CancelToken) -> OperationResponse;
    /// Answer `SQLColumns`.
    fn get_columns(
        &mut self,
        request: GetColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLPrimaryKeys`.
    fn get_primary_keys(
        &mut self,
        request: GetPrimaryKeysRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLForeignKeys`.
    fn get_foreign_keys(
        &mut self,
        request: GetForeignKeysRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLStatistics`.
    fn get_statistics(
        &mut self,
        request: GetStatisticsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLProcedures`.
    fn get_procedures(
        &mut self,
        request: GetProceduresRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLProcedureColumns`.
    fn get_procedure_columns(
        &mut self,
        request: GetProcedureColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLTablePrivileges`.
    fn get_table_privileges(
        &mut self,
        request: GetTablePrivilegesRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLColumnPrivileges`.
    fn get_column_privileges(
        &mut self,
        request: GetColumnPrivilegesRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
    /// Answer `SQLSpecialColumns`.
    fn get_special_columns(
        &mut self,
        request: GetSpecialColumnsRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
}

/// Optional statement and connection attribute backend.
pub trait AttributeBackend: Send + 'static {
    /// Set one statement attribute.
    fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    /// Read one statement attribute.
    fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
    /// Set one connection attribute.
    fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    /// Read one connection attribute.
    fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
}

/// Optional backend for `SQLGetInfo` requests.
pub trait InfoBackend: Send + 'static {
    /// Answer one `get_info` request.
    fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse;
}

/// Optional positioned-update backend (`SQLSetPos`).
pub trait SetPosBackend: Send + 'static {
    /// Apply one positioned operation.
    fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse;
}

/// Optional bulk-operation backend (`SQLBulkOperations` and multirow
/// `SQLSetPos`).
pub trait BulkBackend: Send + 'static {
    /// Apply one bulk operation request.
    fn bulk(&mut self, request: BulkRequest) -> OperationResponse;
}

/// Optional mid-session authentication refresh backend.
pub trait AuthRefreshBackend: Send + 'static {
    /// Answer one `refresh_auth` request.
    fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse;
}

/// Optional database/schema name enumeration backend.
pub trait EnumerationBackend: Send + 'static {
    /// Answer one `enumerate` request.
    fn enumerate(&mut self, request: EnumerateRequest) -> EnumerateResponse;
}

/// Optional pre-connect authentication configuration backend.
pub trait AuthConfigBackend: Send + 'static {
    /// Answer one `auth_config` request.
    fn auth_config(&mut self, request: AuthConfigRequest) -> AuthConfigResponse;
}

/// Optional backend-owned SQL type catalog backend.
pub trait TypeInfoBackend: Send + 'static {
    /// Answer one `get_type_info` request.
    fn get_type_info(
        &mut self,
        request: GetTypeInfoRequest,
        cancel: &CancelToken,
    ) -> OperationResponse;
}

/// Optional transaction completion backend.
pub trait EndTranBackend: Send + 'static {
    /// Answer one `end_tran` request.
    fn end_tran(&mut self, request: EndTranRequest) -> OperationResponse;
}
