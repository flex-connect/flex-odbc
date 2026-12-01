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
