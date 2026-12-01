//! Protobuf projection and response construction. The domain model stays
//! protobuf-free; every proto type is built here.

mod response_factory;
mod result_projection;

pub use response_factory::ResponseFactory;
pub use result_projection::ResultProjection;
