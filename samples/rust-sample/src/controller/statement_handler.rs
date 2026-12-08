use flex_odbc_proto::{DescribeParamResponse, OperationResponse, Parameter};

use crate::backend::Backend;
use crate::model::{
    ColumnFilters, ColumnPrivilegeFilters, ForeignKeyFilters, PrimaryKeyFilters,
    ProcedureColumnFilters, ProceduresFilters, SpecialColumnFilters, StatisticsFilters,
    TableFilters, TablePrivilegeFilters,
};

/// Statement-level operations.
pub struct StatementHandler;

impl StatementHandler {
    pub fn prepare<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        query: &str,
    ) -> OperationResponse {
        backend.prepare(connection_id, statement_id, query)
    }

    pub fn describe_param<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        parameter_number: u32,
    ) -> DescribeParamResponse {
        backend.describe_param(connection_id, statement_id, parameter_number)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn exec_direct<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse {
        backend.exec_direct_with(
            connection_id,
            statement_id,
            query,
            parameters,
            max_rows,
            static_cursor,
            row_limit,
        )
    }

    pub fn execute<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse {
        backend.execute_with(
            connection_id,
            statement_id,
            parameters,
            max_rows,
            static_cursor,
            row_limit,
        )
    }

    pub fn fetch<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        start_row: u64,
    ) -> OperationResponse {
        backend.fetch_at(connection_id, statement_id, max_rows, start_row)
    }

    pub fn get_tables<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &TableFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_tables(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_columns<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_columns(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_primary_keys<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &PrimaryKeyFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_primary_keys(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_statistics<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &StatisticsFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_statistics(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_special_columns<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &SpecialColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_special_columns(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_procedures<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &ProceduresFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_procedures(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_procedure_columns<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &ProcedureColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_procedure_columns(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_table_privileges<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &TablePrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_table_privileges(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_column_privileges<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnPrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_column_privileges(connection_id, statement_id, filters, max_rows)
    }

    pub fn get_foreign_keys<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        filters: &ForeignKeyFilters,
        max_rows: u32,
    ) -> OperationResponse {
        backend.get_foreign_keys(connection_id, statement_id, filters, max_rows)
    }

    pub fn free_stmt<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
    ) -> OperationResponse {
        backend.free_stmt(connection_id, statement_id)
    }
}
