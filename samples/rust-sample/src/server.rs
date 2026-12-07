use std::io::{self, Read, Write};

use flex_odbc_proto::Request;
use prost::Message;

use crate::backend::Backend;
use crate::controller::RequestRouter;
use crate::transport::FrameCodec;

/// Serve requests until EOF or `free_env`.
pub(crate) fn serve<B: Backend, R: Read, W: Write>(
    backend: &mut B,
    reader: &mut R,
    writer: &mut W,
) -> io::Result<()> {
    loop {
        let Some(payload) = FrameCodec::read(reader)? else {
            return Ok(());
        };

        let request = match Request::decode(payload.as_slice()) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("rust-sidecar: undecodable request: {error}");
                return Ok(());
            }
        };

        let result = RequestRouter::route(request, backend);
        FrameCodec::write(writer, &result.response.encode_to_vec())?;

        if result.close {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response, request, response};
    use prost::Message;

    use super::serve;
    use crate::PROTOCOL_VERSION;
    use crate::test_support::backend;
    use crate::transport::FrameCodec;

    #[test]
    fn default_build_still_serves_the_pipe_handshake() {
        let mut backend = backend();
        let hello = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(request::Body::Hello(Default::default())),
        };
        let alloc_env = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 2,
            body: Some(request::Body::AllocEnv(Default::default())),
        };

        let mut input = Vec::new();
        FrameCodec::write(&mut input, &hello.encode_to_vec()).expect("hello frame");
        FrameCodec::write(&mut input, &alloc_env.encode_to_vec()).expect("alloc_env frame");

        let mut output = Vec::new();
        serve(&mut backend, &mut input.as_slice(), &mut output).expect("serve");

        let mut cursor = output.as_slice();
        let hello_reply = Response::decode(
            FrameCodec::read(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("hello reply");
        assert_eq!(hello_reply.request_id, 1);
        assert!(matches!(
            hello_reply.body,
            Some(response::Body::Hello(HelloResponse {
                version: 1,
                supports_cancel: false,
                ..
            }))
        ));

        let alloc_env_reply = Response::decode(
            FrameCodec::read(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("alloc_env reply");
        assert_eq!(alloc_env_reply.request_id, 2);
        assert!(matches!(
            alloc_env_reply.body,
            Some(response::Body::Operation(OperationResponse {
                success: true,
                ..
            }))
        ));
    }
}
