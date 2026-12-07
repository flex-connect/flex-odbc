#![cfg(feature = "grpc")]
//! Compile-time proof that the generated gRPC stubs reuse this crate's message
//! types.
//!
//! `extern_path` maps `dev.flexconnect.odbc` to `crate`, so the generated
//! client and server must name `flex_odbc_proto::Request` and
//! `flex_odbc_proto::Response`. If the codegen emitted private duplicate
//! messages instead, the `impl` and the `call` method below would not compile.

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::grpc::sidecar_server::{Sidecar, SidecarServer};
use flex_odbc_proto::tonic::codegen::async_trait;
use flex_odbc_proto::{Request, Response};

struct Stub;

#[async_trait]
impl Sidecar for Stub {
    async fn call(
        &self,
        request: flex_odbc_proto::tonic::Request<Request>,
    ) -> Result<flex_odbc_proto::tonic::Response<Response>, flex_odbc_proto::tonic::Status> {
        let _ = request;
        Ok(flex_odbc_proto::tonic::Response::new(Response::default()))
    }
}

/// References the generated client's unary `call` method with the crate's
/// `Request` and `Response`.
#[allow(dead_code)]
async fn client_call(
    mut client: SidecarClient<flex_odbc_proto::tonic::transport::Channel>,
    request: Request,
) -> Result<Response, flex_odbc_proto::tonic::Status> {
    client
        .call(request)
        .await
        .map(flex_odbc_proto::tonic::Response::into_inner)
}

#[test]
fn generated_stubs_use_crate_message_types() {
    // Naming the generated types and functions forces their signatures to be
    // type-checked, without starting a server or opening a channel.
    let _ = client_call;
    let _ = SidecarServer::new(Stub);
}
