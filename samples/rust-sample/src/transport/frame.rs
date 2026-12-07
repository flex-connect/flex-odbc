use std::io::{self, Read, Write};

/// Must match the host's frame limit.
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Encodes and decodes length-prefixed frames.
pub struct FrameCodec;

impl FrameCodec {
    /// Read one length-prefixed frame. `Ok(None)` means the host closed the pipe.
    pub fn read<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
        let mut length_bytes = [0u8; 4];
        match reader.read_exact(&mut length_bytes) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(error),
        }

        let length = u32::from_le_bytes(length_bytes) as usize;
        if length == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "empty frame"));
        }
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
    pub fn write<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
        writer.write_all(&(payload.len() as u32).to_le_bytes())?;
        writer.write_all(payload)?;
        writer.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const CONFORMANCE_VECTOR: &str =
        include_str!("../../../../test-data/frame-conformance-vector.json");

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

    fn read_wire(wire: Vec<u8>) -> io::Error {
        FrameCodec::read(&mut Cursor::new(wire)).expect_err("frame is rejected")
    }

    #[test]
    fn conformance_vector_length_round_trips() {
        let case = conformance_case("length");
        assert_eq!(case["expect"].as_str(), Some("roundtrip"));
        let payload = hex_bytes(&case, "payload_hex");
        let wire = hex_bytes(&case, "wire_hex");

        let mut buffer = Vec::new();
        FrameCodec::write(&mut buffer, &payload).expect("write");
        assert_eq!(buffer, wire);
        let decoded = FrameCodec::read(&mut Cursor::new(wire))
            .expect("read")
            .expect("frame present");
        assert_eq!(decoded, payload);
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
        FrameCodec::write(&mut buffer, &payload).expect("write");
        assert_eq!(buffer, wire);
        let decoded = FrameCodec::read(&mut Cursor::new(wire))
            .expect("read")
            .expect("frame present");
        assert_eq!(decoded, payload);
    }

    #[test]
    fn conformance_vector_empty_frame_is_rejected() {
        let case = conformance_case("empty-frame");
        assert_eq!(case["expect"].as_str(), Some("reject-empty"));

        let error = read_wire(hex_bytes(&case, "wire_hex"));
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn conformance_vector_oversize_is_rejected() {
        let case = conformance_case("64-mib-oversize");
        assert_eq!(case["expect"].as_str(), Some("reject-too-large"));

        let error = read_wire(hex_bytes(&case, "wire_hex"));
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn conformance_vector_truncated_frame_is_unexpected_eof() {
        let case = conformance_case("truncated-frame");
        assert_eq!(case["expect"].as_str(), Some("reject-truncated"));

        let error = read_wire(hex_bytes(&case, "wire_hex"));
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }
}
