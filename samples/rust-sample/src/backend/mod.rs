//! The sidecar implementer surface. The backend owns connection and cursor
//! state and answers each protocol operation.

mod csv_backend;
mod customer_types_provider;
mod held_token;
mod longvarchar_200kb_provider;
mod type_info;

use flex_odbc_proto::{
    AttributeResponse, AuthMaterial, DescribeParamResponse, GetInfoResponse, OAuth2Auth,
    OperationResponse, Parameter, RefreshAuthResponse, SetPosRequest, set_attribute_request,
};

use crate::model::{
    CancelFlag, ColumnFilters, ColumnPrivilegeFilters, ForeignKeyFilters, PrimaryKeyFilters,
    ProcedureColumnFilters, ProceduresFilters, SpecialColumnFilters, StatisticsFilters,
    TableFilters, TablePrivilegeFilters,
};
use crate::view::ResponseFactory;

pub use csv_backend::{CUSTOMER_TYPES_SQL, CsvBackend, LONGVARCHAR_200KB_SQL};

/// The implementer surface. [`CsvBackend`] answers the fixture queries.
pub trait Backend {
    /// Install the cancellation check for the operation the router is about to
    /// dispatch. A backend that cannot interrupt ignores it.
    fn set_cancel(&mut self, _cancel: CancelFlag) {}

    /// Initialize the environment (load client libraries, read configuration).
    fn alloc_env(&mut self) -> OperationResponse {
        ResponseFactory::success(0)
    }

    /// Release the environment.
    fn free_env(&mut self) {}

    /// Apply an environment attribute such as `SQL_ATTR_ODBC_VERSION`.
    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse;

    /// Create a connection object. The returned `connection_id` must be unique.
    fn alloc_connect(&mut self) -> OperationResponse;

    /// Open the data source for an allocated connection object. When `auth` is
    /// present it is authoritative and the connection string's credential keys
    /// are not parsed.
    fn connect(
        &mut self,
        connection_id: u64,
        connection_string: &str,
        auth: Option<&AuthMaterial>,
    ) -> OperationResponse;

    /// Close the data source, keeping the connection object allocated.
    fn disconnect(&mut self, connection_id: u64) -> OperationResponse;

    /// Release a connection object.
    fn free_connect(&mut self, connection_id: u64) -> OperationResponse;

    /// Replace the access token a connection holds for later operations.
    /// A backend that has no per-connection token rejects the frame.
    fn refresh_auth(
        &mut self,
        _connection_id: u64,
        _auth: Option<&OAuth2Auth>,
    ) -> RefreshAuthResponse {
        ResponseFactory::refresh_auth_failure("HY000", "refresh_auth is not supported")
    }

    /// Prepare SQL text on a statement. The starter accepts any text and
    /// records its `?` markers; `describe_param` reads them back.
    fn prepare(&mut self, connection_id: u64, statement_id: u64, query: &str) -> OperationResponse;

    /// Return one parameter marker's SQL metadata for the prepared statement.
    fn describe_param(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameter_number: u32,
    ) -> DescribeParamResponse;

    /// Execute SQL text directly on a statement. The starter answers only its
    /// fixture query and returns `HYC00` for any other text.
    fn exec_direct(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        parameters: &[Parameter],
        max_rows: u32,
    ) -> OperationResponse {
        self.exec_direct_with(
            connection_id,
            statement_id,
            query,
            parameters,
            max_rows,
            false,
            0,
        )
    }

    /// Execute SQL text with the static-cursor request. `row_limit` bounds the
    /// retained snapshot when it is nonzero.
    #[allow(clippy::too_many_arguments)]
    fn exec_direct_with(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse;

    /// Execute the query a successful prepare stored on the statement, with the
    /// current bound input parameters.
    fn execute(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameters: &[Parameter],
        max_rows: u32,
    ) -> OperationResponse {
        self.execute_with(connection_id, statement_id, parameters, max_rows, false, 0)
    }

    /// Execute the prepared query with the static-cursor request.
    fn execute_with(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse;

    /// Advance the statement to the next result set or row count of the batch
    /// its execute returned, discarding the current result.
    fn more_results(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the next page of rows for a statement's open cursor.
    fn fetch(&mut self, connection_id: u64, statement_id: u64, max_rows: u32) -> OperationResponse {
        self.fetch_at(connection_id, statement_id, max_rows, 0, 0, 0)
    }

    /// Return the page a fetch names. `start_row` is a 1-based absolute row (0
    /// is the next page); a non-zero `bookmark` names a static-snapshot row and
    /// `bookmark_offset` moves the rowset start relative to it.
    fn fetch_at(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        start_row: u64,
        bookmark: u64,
        bookmark_offset: i64,
    ) -> OperationResponse;

    /// Position, refresh, update, or delete one row of a static snapshot
    /// (ADR 0010 decision 13). A backend without snapshot mutation answers
    /// `HYC00`.
    fn set_pos(
        &mut self,
        _connection_id: u64,
        _statement_id: u64,
        _request: &SetPosRequest,
    ) -> OperationResponse {
        ResponseFactory::failure("HYC00", "SQLSetPos is not supported")
    }

    /// Return the data source's type catalog, replacing the statement's query
    /// state with the catalog cursor (ADR 0026).
    fn get_type_info(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        data_type: i32,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the tables matching the four catalog filters, replacing the
    /// statement's query state with the catalog cursor.
    fn get_tables(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &TableFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the columns matching the four catalog filters, replacing the
    /// statement's query state with the catalog cursor.
    fn get_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the primary-key columns of one table, replacing the statement's
    /// query state with the catalog cursor.
    fn get_primary_keys(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &PrimaryKeyFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the statistics and indexes of one table, replacing the
    /// statement's query state with the catalog cursor.
    fn get_statistics(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &StatisticsFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the special columns of one table, replacing the statement's
    /// query state with the catalog cursor.
    fn get_special_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &SpecialColumnFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the procedures matching the three catalog filters, replacing the
    /// statement's query state with the catalog cursor.
    fn get_procedures(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ProceduresFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the procedure columns matching the four catalog filters,
    /// replacing the statement's query state with the catalog cursor.
    fn get_procedure_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ProcedureColumnFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the table privileges matching the three catalog filters,
    /// replacing the statement's query state with the catalog cursor.
    fn get_table_privileges(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &TablePrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the column privileges matching the four catalog filters,
    /// replacing the statement's query state with the catalog cursor.
    fn get_column_privileges(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnPrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the foreign keys that relate the two tables, replacing the
    /// statement's query state with the catalog cursor.
    fn get_foreign_keys(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ForeignKeyFilters,
        max_rows: u32,
    ) -> OperationResponse;

    /// Release a statement and any pending results it owns.
    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse;

    /// Release the statement's cursor state (active-cursor slot, pending page,
    /// catalog cursor, and static snapshot) while keeping its prepared text,
    /// retained direct-execute text, and attributes. Idempotent.
    fn free_cursor(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse;

    /// Store one forwarded statement attribute by its raw ODBC identifier and
    /// value; the backend owns the policy (ADR 0012 decision 3).
    fn set_attribute(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse;

    /// Read one forwarded statement attribute by its raw ODBC identifier.
    fn get_attribute(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
    ) -> AttributeResponse;

    /// Store one forwarded connection attribute by its raw ODBC identifier and
    /// value; the backend owns the per-connection store and policy.
    fn set_connection_attribute(
        &mut self,
        connection_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse;

    /// Read one forwarded connection attribute by its raw ODBC identifier.
    fn get_connection_attribute(&mut self, connection_id: u64, attribute: i32)
    -> AttributeResponse;

    /// Answer a backend-specific connection information type (`SQLGetInfo`).
    fn get_info(&mut self, connection_id: u64, info_type: u32) -> GetInfoResponse;
}
