//! SQL `GUID` to the C `SQLGUID` structure and canonical character text.
//!
//! The wire carries a GUID as the canonical 16 bytes (`6f9619ff-8b86-d011-
//! b42d-00c04fc964ff` without hyphens, big-endian per field). `SQLGUID` stores
//! the first three fields little-endian and the last eight bytes unchanged, so
//! conversion reorders the leading ten bytes. The character form is the
//! 36-character uppercase canonical text.

/// The 16-byte `SQLGUID` layout from canonical wire bytes, or `None` when the
/// wire value is not exactly 16 bytes.
pub fn sqlguid_bytes(canonical: &[u8]) -> Option<[u8; 16]> {
    let canonical: [u8; 16] = canonical.try_into().ok()?;
    let mut guid = [0_u8; 16];
    guid[0..4].copy_from_slice(&[canonical[3], canonical[2], canonical[1], canonical[0]]);
    guid[4..6].copy_from_slice(&[canonical[5], canonical[4]]);
    guid[6..8].copy_from_slice(&[canonical[7], canonical[6]]);
    guid[8..16].copy_from_slice(&canonical[8..16]);
    Some(guid)
}

/// The 36-character uppercase canonical text of a canonical wire GUID.
pub fn render_text(canonical: &[u8]) -> Option<String> {
    if canonical.len() != 16 {
        return None;
    }
    const NIBBLES: [u8; 16] = *b"0123456789ABCDEF";
    let mut text = String::with_capacity(36);
    for (index, byte) in canonical.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push(char::from(NIBBLES[usize::from(byte >> 4)]));
        text.push(char::from(NIBBLES[usize::from(byte & 0x0F)]));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::{render_text, sqlguid_bytes};

    const CANONICAL: [u8; 16] = [
        0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64,
        0xff,
    ];
    const SQLGUID: [u8; 16] = [
        0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64,
        0xff,
    ];

    #[test]
    fn sqlguid_reorders_the_leading_fields() {
        assert_eq!(sqlguid_bytes(&CANONICAL), Some(SQLGUID));
        assert_eq!(sqlguid_bytes(&[1, 2]), None);
    }

    #[test]
    fn sqlguid_bytes_is_its_own_inverse() {
        assert_eq!(sqlguid_bytes(&SQLGUID), Some(CANONICAL));
    }

    #[test]
    fn text_is_uppercase_canonical() {
        assert_eq!(
            render_text(&CANONICAL).as_deref(),
            Some("6F9619FF-8B86-D011-B42D-00C04FC964FF")
        );
        assert_eq!(render_text(&[1]), None);
    }

    #[test]
    fn guid_text_allocates_o1_per_cell() {
        let (text, allocations) =
            crate::odbc::convert::alloc_counter::count_allocations(|| render_text(&CANONICAL));
        assert_eq!(
            text.as_deref(),
            Some("6F9619FF-8B86-D011-B42D-00C04FC964FF")
        );
        assert!(
            allocations <= 2,
            "guid text allocated {allocations} times for one cell; it must be O(1)"
        );
    }
}
