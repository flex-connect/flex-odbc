//! The `DecimalValue.unscaled_be` wire form: a signed two's-complement
//! big-endian integer with a minimal length.
//!
//! `unscaled_be` widens the exact-decimal domain past `i64` to `i128`, which
//! holds DECIMAL(38) (`10^38 - 1 < 2^127`). A non-empty field is authoritative
//! over the legacy `unscaled` fallback. The sender emits the minimal form; the
//! receiver accepts redundant sign extension as long as the value fits `i128`.

/// The largest magnitude `SQL_NUMERIC_STRUCT` and DECIMAL(38) represent:
/// `10^38 - 1`.
pub const MAX_NUMERIC_MAGNITUDE: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

/// The unscaled value did not fit `i128`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfRange;

/// Encode a value as the minimal two's-complement big-endian form.
///
/// Zero encodes as the empty byte string, so the field is absent. A negative
/// value drops redundant leading `0xFF` bytes; a non-negative value drops
/// redundant leading `0x00` bytes (keeping one when the next byte's high bit is
/// set, so the sign stays positive).
pub fn encode_unscaled_be(value: i128) -> Vec<u8> {
    if value == 0 {
        return Vec::new();
    }
    let bytes = value.to_be_bytes();
    let fill = if value < 0 { 0xFF } else { 0x00 };
    let mut start = 0;
    while start < bytes.len() - 1 {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if bytes[start] == fill && next_sign == (fill == 0xFF) {
            start += 1;
        } else {
            break;
        }
    }
    bytes[start..].to_vec()
}

/// Decode a signed two's-complement big-endian value, accepting redundant sign
/// extension. An empty field is zero; a value outside `i128` is [`OutOfRange`].
pub fn decode_unscaled_be(bytes: &[u8]) -> Result<i128, OutOfRange> {
    if bytes.is_empty() {
        return Ok(0);
    }
    let mut start = 0;
    while start + 1 < bytes.len() {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if (bytes[start] == 0x00 && !next_sign) || (bytes[start] == 0xFF && next_sign) {
            start += 1;
        } else {
            break;
        }
    }
    let significant = &bytes[start..];
    if significant.len() > 16 {
        return Err(OutOfRange);
    }
    let mut value: i128 = if significant[0] & 0x80 != 0 { -1 } else { 0 };
    for &byte in significant {
        value = (value << 8) | i128::from(byte);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_encodings_match_the_pinned_bytes() {
        assert_eq!(encode_unscaled_be(0), Vec::<u8>::new());
        assert_eq!(encode_unscaled_be(1), [0x01]);
        assert_eq!(encode_unscaled_be(-1), [0xFF]);
        assert_eq!(
            encode_unscaled_be(MAX_NUMERIC_MAGNITUDE),
            [
                0x4B, 0x3B, 0x4C, 0xA8, 0x5A, 0x86, 0xC4, 0x7A, 0x09, 0x8A, 0x22, 0x3F, 0xFF, 0xFF,
                0xFF, 0xFF,
            ]
        );
        // The negative form is the two's complement in the same width; the
        // minimal form starts with 0xB4 (the complement of 0x4B).
        assert_eq!(encode_unscaled_be(-MAX_NUMERIC_MAGNITUDE)[0], 0xB4);
        // A positive value whose top significant byte has the high bit set
        // keeps a leading 0x00.
        assert_eq!(encode_unscaled_be(0x80), [0x00, 0x80]);
        assert_eq!(encode_unscaled_be(-0x81), [0xFF, 0x7F]);
    }

    #[test]
    fn decoding_accepts_redundant_sign_extension() {
        assert_eq!(decode_unscaled_be(&[]), Ok(0));
        assert_eq!(decode_unscaled_be(&[0x01]), Ok(1));
        assert_eq!(decode_unscaled_be(&[0xFF]), Ok(-1));
        // 17 bytes of 0xFF still represent -1.
        assert_eq!(decode_unscaled_be(&[0xFF; 17]), Ok(-1));
        assert_eq!(decode_unscaled_be(&[0x00; 20]), Ok(0));
        assert_eq!(decode_unscaled_be(&[0x00, 0x80]), Ok(0x80));
        assert_eq!(decode_unscaled_be(&[0xFF, 0x7F]), Ok(-0x81));
    }

    #[test]
    fn a_value_above_i128_is_out_of_range() {
        let mut bytes = vec![0x00];
        bytes.extend_from_slice(&[0xFF; 17]);
        assert_eq!(decode_unscaled_be(&bytes), Err(OutOfRange));
        let mut negative = vec![0xFF];
        negative.extend_from_slice(&[0x00; 17]);
        assert_eq!(decode_unscaled_be(&negative), Err(OutOfRange));
    }

    #[test]
    fn every_value_round_trips() {
        for value in [
            0,
            1,
            -1,
            255,
            256,
            -256,
            i64::MAX as i128,
            i64::MIN as i128,
            MAX_NUMERIC_MAGNITUDE,
            -MAX_NUMERIC_MAGNITUDE,
            i128::MAX,
            i128::MIN,
        ] {
            let encoded = encode_unscaled_be(value);
            assert_eq!(decode_unscaled_be(&encoded), Ok(value), "{value}");
        }
    }
}
