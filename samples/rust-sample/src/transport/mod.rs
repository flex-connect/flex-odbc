//! Wire framing: a 4-byte little-endian length followed by a protobuf payload.

mod frame;

pub use frame::FrameCodec;
