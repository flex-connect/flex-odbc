use flex_odbc_proto::{
    AuthMaterial, GetInfoResponse, OAuth2Auth, OperationResponse, RefreshAuthResponse,
};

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
        auth: Option<&AuthMaterial>,
    ) -> OperationResponse {
        backend.connect(connection_id, connection_string, auth)
    }

    pub fn disconnect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.disconnect(connection_id)
    }

    pub fn free_connect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.free_connect(connection_id)
    }

    pub fn refresh_auth<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        auth: Option<&OAuth2Auth>,
    ) -> RefreshAuthResponse {
        backend.refresh_auth(connection_id, auth)
    }

    pub fn get_info<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        info_type: u32,
    ) -> GetInfoResponse {
        backend.get_info(connection_id, info_type)
    }
}
