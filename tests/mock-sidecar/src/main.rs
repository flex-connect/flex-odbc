//! A minimal sidecar used by the host's end-to-end tests.
//!
//! It speaks exactly the protocol the real sidecars speak: 4-byte
//! little-endian length prefix plus protobuf, over stdin/stdout, with all
//! logging on stderr.
//!
//! Behaviour is driven by environment variables:
//! - `MOCK_SIDECAR_MODE=ok|fail|close|garbage` (default `ok`)
//! - `MOCK_SIDECAR_SQLSTATE`, `MOCK_SIDECAR_MESSAGE` (failure record)
//! - `MOCK_SIDECAR_REPORT=<file>` — append every received connection string
//! - `MOCK_SIDECAR_PIDFILE=<file>` — write this process id at startup

use std::io::{Read, Write};

use flex_odbc_proto::{DisconnectResponse, DriverConnectRequest, DriverConnectResponse};
use prost::Message;

const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn main() {
    let mode = env_var("MOCK_SIDECAR_MODE").unwrap_or_else(|| "ok".to_owned());

    if let Some(pidfile) = env_var("MOCK_SIDECAR_PIDFILE") {
        let _ = std::fs::write(pidfile, std::process::id().to_string());
    }

    if mode == "close" {
        return;
    }

    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    let stdout = std::io::stdout();
    let mut writer = stdout.lock();

    loop {
        let payload = match read_frame(&mut reader) {
            Ok(Some(payload)) => payload,
            Ok(None) => break,
            Err(error) => {
                eprintln!("mock-sidecar: framing error: {error}");
                break;
            }
        };

        if mode == "garbage" {
            // A well-formed frame carrying bytes that are not valid protobuf,
            // so the host fails while decoding rather than while framing.
            let _ = write_frame(&mut writer, &[0xFF]);
            break;
        }

        // The protocol is ordered and has no type tag. `DisconnectRequest {}`
        // encodes to zero bytes, so an empty frame is the disconnect.
        if payload.is_empty() {
            let response = DisconnectResponse { success: true };
            let _ = write_frame(&mut writer, &response.encode_to_vec());
            break;
        }

        let request = match DriverConnectRequest::decode(payload.as_slice()) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("mock-sidecar: could not decode the connect request: {error}");
                break;
            }
        };

        if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(report)
                .and_then(|mut file| writeln!(file, "{}", request.connection_string));
        }

        let should_fail = mode == "fail" || request.connection_string.contains("FAIL");
        let response = if should_fail {
            DriverConnectResponse {
                success: false,
                sql_state: env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned()),
                error_message: env_var("MOCK_SIDECAR_MESSAGE")
                    .unwrap_or_else(|| "mock connection failure".to_owned()),
            }
        } else {
            DriverConnectResponse {
                success: true,
                sql_state: "00000".to_owned(),
                error_message: String::new(),
            }
        };

        if write_frame(&mut writer, &response.encode_to_vec()).is_err() {
            break;
        }
    }
}

fn read_frame<R: Read>(reader: &mut R) -> std::io::Result<Option<Vec<u8>>> {
    let mut length_bytes = [0u8; 4];
    match reader.read_exact(&mut length_bytes) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }

    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> std::io::Result<()> {
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}
