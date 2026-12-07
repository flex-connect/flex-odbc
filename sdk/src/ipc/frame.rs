//! Length-prefixed framing.
//!
//! Wire format: a 4-byte little-endian payload length followed by the protobuf
//! payload. The explicit endianness keeps the format stable across platforms and
//! matches the C# sidecar's `BitConverter` and Java's `ByteBuffer`.
//!
//! Reads are bounded: a hostile or broken sidecar cannot make the host allocate
//! an arbitrary amount of memory.

use std::io::{Read, Write};

use crate::error::FrameError;

/// Largest frame the host will accept. Result sets are batched, so anything
/// larger indicates a framing error rather than legitimate traffic.
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Write a single frame.
///
/// Prefix and payload go out in one buffer because some sidecars (notably the
/// C# sample) read the payload with a single `Stream.Read`, which is not robust
/// to short reads.
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> Result<(), FrameError> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let length = u32::try_from(payload.len()).map_err(|_| FrameError::TooLarge(payload.len()))?;

    let mut buffer = Vec::with_capacity(4 + payload.len());
    buffer.extend_from_slice(&length.to_le_bytes());
    buffer.extend_from_slice(payload);
    writer.write_all(&buffer)?;
    writer.flush()?;
    Ok(())
}

/// Read a single frame, returning its payload.
///
/// A zero-length payload is a protocol error: every message is a versioned
/// Request/Response envelope, so an empty frame is never valid.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Vec<u8>, FrameError> {
    let mut length_bytes = [0u8; 4];
    read_exact(reader, &mut length_bytes)?;

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 {
        return Err(FrameError::Empty);
    }
    if length > MAX_FRAME_BYTES {
        // Reject before allocating.
        return Err(FrameError::TooLarge(length));
    }

    let mut payload = vec![0u8; length];
    read_exact(reader, &mut payload)?;
    Ok(payload)
}

fn read_exact<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), FrameError> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            FrameError::Closed
        } else {
            FrameError::Io(error)
        }
    })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn prefix_is_little_endian() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, b"ab").expect("write");
        // A length of 2 is 02 00 00 00 on the wire.
        assert_eq!(&buffer[..4], &[0x02, 0x00, 0x00, 0x00]);
        assert_eq!(&buffer[4..], b"ab");
    }

    #[test]
    fn reads_a_little_endian_prefix() {
        // 256 bytes encoded little-endian must be interpreted as 256.
        let mut wire = vec![0x00, 0x01, 0x00, 0x00];
        wire.extend(std::iter::repeat_n(0xABu8, 256));
        let payload = read_frame(&mut Cursor::new(wire)).expect("read");
        assert_eq!(payload.len(), 256);
    }

    #[test]
    fn round_trip() {
        let payload = b"hello protobuf".to_vec();
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &payload).expect("write");
        let decoded = read_frame(&mut Cursor::new(buffer)).expect("read");
        assert_eq!(decoded, payload);
    }

    #[test]
    fn zero_length_frame_is_rejected() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &[]).expect("write");
        let result = read_frame(&mut Cursor::new(buffer));
        assert!(matches!(result, Err(FrameError::Empty)));
    }

    #[test]
    fn oversized_length_is_rejected_before_allocating() {
        // A prefix claiming 4 GiB - 1 with no payload behind it.
        let prefix = u32::MAX.to_le_bytes();
        let result = read_frame(&mut Cursor::new(prefix.to_vec()));
        assert!(matches!(result, Err(FrameError::TooLarge(_))));
    }

    #[test]
    fn eof_before_length_prefix_is_closed() {
        let result = read_frame(&mut Cursor::new(Vec::new()));
        assert!(matches!(result, Err(FrameError::Closed)));
    }

    #[test]
    fn eof_mid_payload_is_closed() {
        let mut data = 10u32.to_le_bytes().to_vec();
        data.extend_from_slice(b"short");
        let result = read_frame(&mut Cursor::new(data));
        assert!(matches!(result, Err(FrameError::Closed)));
    }

    /// A reader that returns at most `chunk` bytes per call, like a pipe.
    struct ChunkedReader {
        data: Vec<u8>,
        position: usize,
        chunk: usize,
    }

    impl Read for ChunkedReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let remaining = self.data.len() - self.position;
            let count = buffer.len().min(remaining).min(self.chunk);
            buffer[..count].copy_from_slice(&self.data[self.position..self.position + count]);
            self.position += count;
            Ok(count)
        }
    }

    #[test]
    fn short_reads_are_handled() {
        let payload = vec![0xABu8; 64];
        let mut wire = Vec::new();
        write_frame(&mut wire, &payload).expect("write");

        let mut reader = ChunkedReader {
            data: wire,
            position: 0,
            chunk: 3,
        };
        assert_eq!(read_frame(&mut reader).expect("read"), payload);
    }

    const CONFORMANCE_VECTOR: &str =
        include_str!("../../../test-data/frame-conformance-vector.json");

    fn conformance_case(name: &str) -> serde_json::Value {
        let vector: serde_json::Value =
            serde_json::from_str(CONFORMANCE_VECTOR).expect("parse conformance vector");
        assert_eq!(vector["format"], 1, "vector format");
        vector["cases"]
            .as_array()
            .expect("vector cases")
            .iter()
            .find(|case| case["name"] == name)
            .unwrap_or_else(|| panic!("missing vector case {name}"))
            .clone()
    }

    fn hex_bytes(case: &serde_json::Value, field: &str) -> Vec<u8> {
        let text = case[field].as_str().unwrap_or_else(|| panic!("{field}"));
        let digits = text.as_bytes();
        assert!(
            digits.chunks_exact(2).remainder().is_empty(),
            "{field} has an even number of hex digits"
        );
        digits
            .chunks_exact(2)
            .map(|pair| {
                let pair = std::str::from_utf8(pair).expect("hex is ascii");
                u8::from_str_radix(pair, 16).expect("hex digit")
            })
            .collect()
    }

    #[test]
    fn conformance_vector_length_round_trips() {
        let case = conformance_case("length");
        assert_eq!(case["expect"].as_str(), Some("roundtrip"));
        let payload = hex_bytes(&case, "payload_hex");
        let wire = hex_bytes(&case, "wire_hex");

        let mut buffer = Vec::new();
        write_frame(&mut buffer, &payload).expect("write");
        assert_eq!(buffer, wire);
        assert_eq!(read_frame(&mut Cursor::new(wire)).expect("read"), payload);
    }

    #[test]
    fn conformance_vector_endianness_round_trips() {
        let case = conformance_case("endianness");
        assert_eq!(case["expect"].as_str(), Some("roundtrip"));
        let payload = hex_bytes(&case, "payload_hex");
        let wire = hex_bytes(&case, "wire_hex");

        assert_eq!(payload.len(), 256);
        let prefix: [u8; 4] = wire[..4].try_into().expect("length prefix");
        assert_eq!(u32::from_le_bytes(prefix) as usize, payload.len());

        let mut buffer = Vec::new();
        write_frame(&mut buffer, &payload).expect("write");
        assert_eq!(buffer, wire);
        assert_eq!(read_frame(&mut Cursor::new(wire)).expect("read"), payload);
    }

    #[test]
    fn conformance_vector_empty_frame_is_rejected() {
        let case = conformance_case("empty-frame");
        assert_eq!(case["expect"].as_str(), Some("reject-empty"));
        let wire = hex_bytes(&case, "wire_hex");

        let result = read_frame(&mut Cursor::new(wire));
        assert!(matches!(result, Err(FrameError::Empty)));
    }

    #[test]
    fn conformance_vector_oversize_is_rejected() {
        let case = conformance_case("64-mib-oversize");
        assert_eq!(case["expect"].as_str(), Some("reject-too-large"));
        let wire = hex_bytes(&case, "wire_hex");

        let result = read_frame(&mut Cursor::new(wire));
        assert!(matches!(result, Err(FrameError::TooLarge(_))));
    }

    #[test]
    fn conformance_vector_truncated_frame_is_closed() {
        let case = conformance_case("truncated-frame");
        assert_eq!(case["expect"].as_str(), Some("reject-truncated"));
        let wire = hex_bytes(&case, "wire_hex");

        let result = read_frame(&mut Cursor::new(wire));
        assert!(matches!(result, Err(FrameError::Closed)));
    }
}
