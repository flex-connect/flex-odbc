use flex_odbc_proto::OperationResponse;

use crate::backend::Backend;
use crate::view::ResponseFactory;

/// Environment-level operations.
pub struct EnvironmentHandler;

impl EnvironmentHandler {
    pub fn alloc_env<B: Backend>(backend: &mut B) -> OperationResponse {
        backend.alloc_env()
    }

    pub fn free_env<B: Backend>(backend: &mut B) -> OperationResponse {
        backend.free_env();
        ResponseFactory::success(0)
    }

    pub fn set_env_attr<B: Backend>(
        backend: &mut B,
        attribute: i32,
        value: i64,
    ) -> OperationResponse {
        backend.set_env_attr(attribute, value)
    }
}
