use flex_odbc_proto::{
    AttributeResponse, DescribeParamResponse, OperationResponse, Parameter, SetPosRequest,
    set_attribute_request,
};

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
        bookmark: u64,
        bookmark_offset: i64,
    ) -> OperationResponse {
        backend.fetch_at(
            connection_id,
            statement_id,
            max_rows,
            start_row,
            bookmark,
            bookmark_offset,
        )
    }

    pub fn set_pos<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        request: &SetPosRequest,
    ) -> OperationResponse {
        backend.set_pos(connection_id, statement_id, request)
    }

    pub fn more_results<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> OperationResponse {
        backend.more_results(connection_id, statement_id, max_rows)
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

    pub fn free_cursor<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
    ) -> OperationResponse {
        backend.free_cursor(connection_id, statement_id)
    }

    pub fn set_attribute<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        backend.set_attribute(connection_id, statement_id, attribute, value)
    }

    pub fn get_attribute<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        backend.get_attribute(connection_id, statement_id, attribute)
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{AttributeResponse, attribute_response, set_attribute_request};

    use super::StatementHandler;
    use crate::test_support::connected;

    const SQL_ATTR_NOSCAN: i32 = 2;
    const SQL_ATTR_MAX_LENGTH: i32 = 3;
    const SQL_ATTR_ASYNC_ENABLE: i32 = 4;
    const SQL_ATTR_KEYSET_SIZE: i32 = 8;
    const SQL_ATTR_SIMULATE_CURSOR: i32 = 10;
    const SQL_ATTR_USE_BOOKMARKS: i32 = 12;
    const SQL_ATTR_ENABLE_AUTO_IPD: i32 = 15;
    const SQL_ATTR_PARAM_BIND_TYPE: i32 = 18;
    const SQL_ATTR_PARAMSET_SIZE: i32 = 22;
    const SQL_ATTR_METADATA_ID: i32 = 10014;

    fn set(
        backend: &mut impl crate::backend::Backend,
        connection_id: u64,
        attribute: i32,
        value: u64,
    ) -> AttributeResponse {
        StatementHandler::set_attribute(
            backend,
            connection_id,
            1,
            attribute,
            Some(set_attribute_request::Value::Integer(value)),
        )
    }

    fn get(
        backend: &mut impl crate::backend::Backend,
        connection_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        StatementHandler::get_attribute(backend, connection_id, 1, attribute)
    }

    fn integer_value(reply: &AttributeResponse) -> u64 {
        match &reply.value {
            Some(attribute_response::Value::Integer(value)) => *value,
            _ => panic!("expected an integer attribute value"),
        }
    }

    #[test]
    fn set_attribute_policy_matches_the_reference_table() {
        let (mut backend, id) = connected();

        assert!(set(&mut backend, id, SQL_ATTR_NOSCAN, 1).success);
        assert_eq!(integer_value(&get(&mut backend, id, SQL_ATTR_NOSCAN)), 1);

        for value in [1, 2] {
            let reply = set(&mut backend, id, SQL_ATTR_USE_BOOKMARKS, value);
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "HYC00");
        }
        let reply = set(&mut backend, id, SQL_ATTR_USE_BOOKMARKS, 99);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY024");
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_USE_BOOKMARKS)),
            0
        );

        let reply = set(&mut backend, id, SQL_ATTR_ASYNC_ENABLE, 1);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_ASYNC_ENABLE)),
            0
        );

        let reply = set(&mut backend, id, SQL_ATTR_KEYSET_SIZE, 3);
        assert!(reply.success);
        assert_eq!(reply.sql_state, "01S02");
        assert_eq!(integer_value(&reply), 0);
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_KEYSET_SIZE)),
            0
        );
        let reply = set(&mut backend, id, SQL_ATTR_KEYSET_SIZE, u64::MAX);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY024");

        let reply = set(&mut backend, id, SQL_ATTR_ENABLE_AUTO_IPD, 1);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_ENABLE_AUTO_IPD)),
            0
        );

        for attribute in [
            SQL_ATTR_METADATA_ID,
            SQL_ATTR_MAX_LENGTH,
            SQL_ATTR_SIMULATE_CURSOR,
            SQL_ATTR_PARAM_BIND_TYPE,
            SQL_ATTR_PARAMSET_SIZE,
        ] {
            let reply = set(&mut backend, id, attribute, 0);
            assert!(!reply.success, "attribute {attribute} set should fail");
            assert_eq!(reply.sql_state, "HYC00");
            let reply = get(&mut backend, id, attribute);
            assert!(!reply.success, "attribute {attribute} get should fail");
            assert_eq!(reply.sql_state, "HYC00");
        }

        let reply = set(&mut backend, id, SQL_ATTR_NOSCAN, 7);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY024");

        let reply = set(&mut backend, id, 9999, 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY092");
        assert_eq!(get(&mut backend, id, 9999).sql_state, "HY092");
    }

    #[test]
    fn get_attribute_policy_reads_stored_values_and_defaults() {
        let (mut backend, id) = connected();
        assert!(set(&mut backend, id, SQL_ATTR_NOSCAN, 0).success);
        assert_eq!(integer_value(&get(&mut backend, id, SQL_ATTR_NOSCAN)), 0);
        assert!(set(&mut backend, id, SQL_ATTR_NOSCAN, 1).success);
        assert_eq!(integer_value(&get(&mut backend, id, SQL_ATTR_NOSCAN)), 1);
    }
}
