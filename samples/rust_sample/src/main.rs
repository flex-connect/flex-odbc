//! Example flex-odbc sidecar.
//!
//! The host spawns one of these per ODBC connection and speaks
//! `[u32 little-endian length][protobuf payload]` frames over stdin/stdout.
//! stdout carries frames only; diagnostics go to stderr.
//!
//! The wire protocol has no message-type tag. The host sends requests in a
//! known order, and `DisconnectRequest` has no fields (so it encodes to zero
//! bytes); an empty frame therefore means disconnect. Everything else is a
//! `DriverConnectRequest` today; execute/fetch will need an envelope.

use std::io::{self, Read, Write};
use std::process::ExitCode;

use flex_odbc_proto::{DisconnectResponse, DriverConnectRequest, DriverConnectResponse};
use prost::Message;

/// Must match the host's frame limit.
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rust-sidecar: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    eprintln!("rust-sidecar: ready, waiting for frames");

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();

    let mut backend = DemoBackend::default();

    while let Some(frame) = read_frame(&mut input)? {
        if frame.is_empty() {
            let response = backend.disconnect();
            write_frame(&mut output, &response.encode_to_vec())?;
            break;
        }

        let request = match DriverConnectRequest::decode(frame.as_slice()) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("rust-sidecar: undecodable request: {error}");
                break;
            }
        };

        eprintln!(
            "rust-sidecar: connect request for '{}'",
            request.connection_string
        );
        let response = backend.connect(&request.connection_string);
        write_frame(&mut output, &response.encode_to_vec())?;
    }

    Ok(())
}

/// Replace this with real database logic.
trait Backend {
    /// Attempt to open a session. Map failures to a SQLSTATE and a message.
    fn connect(&mut self, connection_string: &str) -> DriverConnectResponse;

    /// Release the session.
    fn disconnect(&mut self) -> DisconnectResponse;
}

/// A placeholder backend that accepts any non-empty connection string.
#[derive(Default)]
struct DemoBackend {
    connected: bool,
}

impl Backend for DemoBackend {
    fn connect(&mut self, connection_string: &str) -> DriverConnectResponse {
        if connection_string.trim().is_empty() {
            return DriverConnectResponse {
                success: false,
                sql_state: "08001".to_owned(),
                error_message: "the connection string is empty".to_owned(),
            };
        }

        // Makes the failure path easy to exercise end to end.
        if connection_string.contains("FAIL") {
            return DriverConnectResponse {
                success: false,
                sql_state: "28000".to_owned(),
                error_message: "the demo backend rejects connection strings containing FAIL"
                    .to_owned(),
            };
        }

        self.connected = true;
        DriverConnectResponse {
            success: true,
            sql_state: "00000".to_owned(),
            error_message: String::new(),
        }
    }

    fn disconnect(&mut self) -> DisconnectResponse {
        eprintln!(
            "rust-sidecar: disconnect (was connected: {})",
            self.connected
        );
        self.connected = false;
        DisconnectResponse { success: true }
    }
}

/// Read one length-prefixed frame. `Ok(None)` means the host closed the pipe.
fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut length_bytes = [0u8; 4];
    match reader.read_exact(&mut length_bytes) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }

    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Write one length-prefixed frame.
fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}
