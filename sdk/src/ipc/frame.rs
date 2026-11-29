//! Length-prefixed framing.
//!
//! Wire format: a 4-byte little-endian payload length followed by the protobuf
//! payload. The C++ wrote a native `uint32_t`, which was little-endian on
//! Windows; making it explicit keeps the format stable for a future Unix port
//! and matches the C# sidecar's `BitConverter` / Java's `ByteBuffer`.
//!
//! Unlike the C++, reads are bounded: a hostile or broken sidecar cannot make
//! the host allocate an arbitrary amount of memory.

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
/// A zero-length payload is legal: `DisconnectRequest {}` encodes to no bytes.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Vec<u8>, FrameError> {
    let mut length_bytes = [0u8; 4];
    read_exact(reader, &mut length_bytes)?;

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 {
        return Ok(Vec::new());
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
    fn zero_length_frame_is_valid() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &[]).expect("write");
        let decoded = read_frame(&mut Cursor::new(buffer)).expect("read");
        assert!(decoded.is_empty());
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
}
