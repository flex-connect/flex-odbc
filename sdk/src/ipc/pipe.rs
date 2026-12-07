//! Pipe transport over a child process's stdin/stdout.

use std::io::{BufReader, Read, Write};

use flex_odbc_proto::{Request, Response};
use prost::Message;

use crate::error::IpcError;
use crate::ipc::frame::{read_frame, write_frame};
use crate::ipc::{SessionReceiver, SessionSender, SessionTransport};

pub struct PipeTransport<W: Write, R: Read> {
    writer: W,
    reader: BufReader<R>,
}

impl<W: Write, R: Read> PipeTransport<W, R> {
    pub fn new(writer: W, reader: R) -> Self {
        Self {
            writer,
            reader: BufReader::new(reader),
        }
    }
}

/// The write half of a pipe transport.
pub struct PipeWriter<W: Write> {
    writer: W,
}

impl<W: Write> PipeWriter<W> {
    pub fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        write_frame(&mut self.writer, &request.encode_to_vec())?;
        Ok(())
    }
}

/// The read half of a pipe transport.
pub struct PipeReader<R: Read> {
    reader: BufReader<R>,
}

impl<R: Read> PipeReader<R> {
    pub fn recv(&mut self) -> Result<Response, IpcError> {
        let payload = read_frame(&mut self.reader)?;
        Ok(Response::decode(payload.as_slice())?)
    }
}

impl<W: Write + Send + 'static, R: Read + Send + 'static> SessionTransport for PipeTransport<W, R> {
    fn into_split(self: Box<Self>) -> (Box<dyn SessionSender>, Box<dyn SessionReceiver>) {
        let Self { writer, reader } = *self;
        (
            Box::new(PipeWriter { writer }),
            Box::new(PipeReader { reader }),
        )
    }
}

impl<W: Write + Send + 'static> SessionSender for PipeWriter<W> {
    fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        PipeWriter::send(self, request)
    }
}

impl<R: Read + Send + 'static> SessionReceiver for PipeReader<R> {
    fn recv(&mut self) -> Result<Response, IpcError> {
        PipeReader::recv(self)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use flex_odbc_proto::{CancelRequest, CancelResponse, request, response};

    use super::*;
    use crate::ipc::PROTOCOL_VERSION;

    fn request() -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(request::Body::Cancel(CancelRequest {
                target_request_id: 3,
            })),
        }
    }

    fn response() -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id: 3,
                accepted: true,
                success: true,
                sql_state: String::new(),
                error_message: String::new(),
            })),
        }
    }

    #[test]
    fn request_round_trips_through_the_pipe_codec() {
        let request = request();
        let mut wire = Vec::new();
        PipeWriter { writer: &mut wire }
            .send(&request)
            .expect("send request");

        let payload = read_frame(&mut Cursor::new(wire)).expect("read frame");
        let decoded = Request::decode(payload.as_slice()).expect("decode request");
        assert_eq!(decoded, request);
    }

    #[test]
    fn response_round_trips_through_the_pipe_codec() {
        let response = response();
        let mut wire = Vec::new();
        write_frame(&mut wire, &response.encode_to_vec()).expect("write response");

        let mut reader = PipeReader {
            reader: BufReader::new(Cursor::new(wire)),
        };
        assert_eq!(reader.recv().expect("recv response"), response);
    }
}
