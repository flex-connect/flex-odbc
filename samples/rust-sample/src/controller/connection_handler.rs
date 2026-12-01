use flex_odbc_proto::OperationResponse;

use crate::backend::Backend;

/// Connection-level operations.
pub struct ConnectionHandler;

impl ConnectionHandler {
    pub fn alloc_connect<B: Backend>(backend: &mut B) -> OperationResponse {
        backend.alloc_connect()
    }

    pub fn connect<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        connection_string: &str,
    ) -> OperationResponse {
        backend.connect(connection_id, connection_string)
    }

    pub fn disconnect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.disconnect(connection_id)
    }

    pub fn free_connect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.free_connect(connection_id)
    }
}
