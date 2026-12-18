#![no_main]

use flex_odbc::odbc::sql_normalize::mappings::normalize_units;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Decode arbitrary bytes as little-endian u16 pairs; an odd trailing byte
    // is ignored. The normalizer must not panic or overflow the stack.
    let units: Vec<u16> = data
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let _ = normalize_units(&units);
});
