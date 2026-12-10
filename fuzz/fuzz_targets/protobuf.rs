#![no_main]

use flex_odbc_proto::{Request, Response};
use libfuzzer_sys::fuzz_target;
use prost::Message;

fuzz_target!(|data: &[u8]| {
    // Both directions of the version-1 envelope accept arbitrary bytes from
    // the peer. Decoding must never panic or over-allocate, and an unknown or
    // truncated field is a normal error, not a crash.
    let _ = Request::decode(data);
    let _ = Response::decode(data);
});
