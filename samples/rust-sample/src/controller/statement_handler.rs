use flex_odbc_proto::OperationResponse;

use crate::backend::Backend;
use crate::view::ResponseFactory;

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

    pub fn exec_direct<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        max_rows: u32,
    ) -> OperationResponse {
        backend.exec_direct(connection_id, statement_id, query, max_rows)
    }

    pub fn fetch<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> OperationResponse {
        backend.fetch(connection_id, statement_id, max_rows)
    }

    pub fn free_stmt<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        statement_id: u64,
    ) -> OperationResponse {
        backend.free_stmt(connection_id, statement_id)
    }

    /// `SQLExecute` is reserved and answered `HY010`.
    pub fn unsupported() -> OperationResponse {
        ResponseFactory::failure("HY010", "not implemented")
    }
}
