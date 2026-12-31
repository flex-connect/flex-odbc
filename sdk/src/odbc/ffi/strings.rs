//! String and buffer helpers at the ANSI/CP_ACP boundary.

use crate::error::DriverError;
use crate::odbc::statement_text::{MAX_STATEMENT_BYTES, MAX_STATEMENT_UNITS};
use crate::odbc::*;
use crate::platform::{decode_ansi, encode_ansi};

/// Upper bound for any single string taken from the application.
pub(super) const MAX_STRING_BYTES: usize = 1 << 20;

/// Upper bound for any wide string taken from the application, in `SQLWCHAR`
/// (16-bit unit) counts. A host limit, not an ODBC rule.
pub(super) const MAX_STRING_UNITS: usize = MAX_STRING_BYTES / 2;

/// Copy `len` bytes from an application pointer that may be unaligned.
///
/// A zero-length copy returns an empty `Vec` without forming a slice from
/// `pointer` (`from_raw_parts` requires alignment even for length 0).
///
/// # Safety
///
/// The caller guarantees `pointer` is readable for `len` bytes.
pub(super) unsafe fn copy_app_bytes(pointer: *const u8, len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(len);
    // SAFETY: the caller guarantees `len` readable bytes; the destination
    // heap buffer is aligned.
    unsafe {
        std::ptr::copy_nonoverlapping(pointer, out.as_mut_ptr(), len);
        out.set_len(len);
    }
    out
}

/// Copy `len` `SQLWCHAR` units from an application pointer that may be
/// unaligned. A zero-length copy does not form a slice from `pointer`.
///
/// # Safety
///
/// The caller guarantees `pointer` is readable for `len` units.
unsafe fn copy_app_wide(pointer: *const SQLWCHAR, len: usize) -> Vec<SQLWCHAR> {
    if len == 0 {
        return Vec::new();
    }
    let mut out = Vec::<SQLWCHAR>::with_capacity(len);
    // SAFETY: the caller guarantees `len` readable units. Copying as bytes
    // tolerates a source that is not aligned for `SQLWCHAR`.
    unsafe {
        std::ptr::copy_nonoverlapping(
            pointer.cast::<u8>(),
            out.as_mut_ptr().cast::<u8>(),
            len * std::mem::size_of::<SQLWCHAR>(),
        );
        out.set_len(len);
    }
    out
}

/// Copy `copied` wide units into an application buffer that may be unaligned
/// and write a terminating NUL unit.
///
/// # Safety
///
/// The caller guarantees `destination` is writable for `copied` units plus a
/// NUL unit.
unsafe fn write_app_wide(destination: *mut SQLWCHAR, units: &[SQLWCHAR], copied: usize) {
    // SAFETY: the caller guarantees `copied` writable units plus a NUL unit.
    // Copying as bytes and `write_unaligned` tolerate a destination that is
    // not aligned for `SQLWCHAR`.
    unsafe {
        std::ptr::copy_nonoverlapping(
            units.as_ptr().cast::<u8>(),
            destination.cast::<u8>(),
            copied * std::mem::size_of::<SQLWCHAR>(),
        );
        destination.add(copied).write_unaligned(0);
    }
}

/// Read a length/pointer pair from the application.
///
/// `SQL_NTS` is the only accepted negative length; it means the string is
/// NUL-terminated and the scan is bounded, unlike `CStr::from_ptr`. Any other
/// negative length is `DriverError::InvalidLength`. A null pointer is an empty
/// string.
pub(super) unsafe fn read_bytes(
    pointer: *const SQLCHAR,
    length: SQLINTEGER,
) -> Result<Vec<u8>, DriverError> {
    // SAFETY: forwarded from the caller.
    unsafe { read_bytes_with_cap(pointer, length, MAX_STRING_BYTES) }
}

/// Read statement text bytes with the statement-text cap.
///
/// The same rules as [`read_bytes`], bounded by [`MAX_STATEMENT_BYTES`].
pub(super) unsafe fn read_statement_bytes(
    pointer: *const SQLCHAR,
    length: SQLINTEGER,
) -> Result<Vec<u8>, DriverError> {
    // SAFETY: forwarded from the caller.
    unsafe { read_bytes_with_cap(pointer, length, MAX_STATEMENT_BYTES) }
}

/// Read a length/pointer pair from the application, bounded by `cap` bytes.
///
/// An explicit length above `cap` is `DriverError::StringTooLong` without
/// reading the buffer; a `SQL_NTS` scan that reaches `cap` without a NUL is
/// `DriverError::StringTooLong` too.
unsafe fn read_bytes_with_cap(
    pointer: *const SQLCHAR,
    length: SQLINTEGER,
    cap: usize,
) -> Result<Vec<u8>, DriverError> {
    if pointer.is_null() {
        return Ok(Vec::new());
    }

    if length < 0 {
        if length != SQL_NTS as SQLINTEGER {
            return Err(DriverError::InvalidLength(length));
        }
        let mut len = 0usize;
        while len < cap {
            // SAFETY: the caller guarantees a readable NUL-terminated buffer.
            // `read_unaligned` tolerates a pointer that is not aligned for
            // `SQLCHAR` (a no-op at align 1, and required at length 0).
            if unsafe { pointer.add(len).read_unaligned() } == 0 {
                // SAFETY: `len` bytes precede the NUL.
                return Ok(unsafe { copy_app_bytes(pointer, len) });
            }
            len += 1;
        }
        return Err(DriverError::StringTooLong);
    }

    let len = length as usize;
    if len > cap {
        return Err(DriverError::StringTooLong);
    }
    // SAFETY: the caller guarantees `length` readable bytes.
    Ok(unsafe { copy_app_bytes(pointer, len) })
}

pub(super) unsafe fn read_string(
    pointer: *const SQLCHAR,
    length: SQLINTEGER,
) -> Result<String, DriverError> {
    // SAFETY: forwarded from the caller.
    let bytes = unsafe { read_bytes(pointer, length)? };
    // ANSI entrypoints receive characters in the active code page, while the
    // sidecar protocol is UTF-8.
    Ok(decode_ansi(&bytes))
}

/// Read a wide length/pointer pair from the application as raw `SQLWCHAR`
/// units.
///
/// The length is a `SQLWCHAR` (16-bit unit) count, per the Unicode entrypoint
/// convention. `SQL_NTS` scans to the first NUL unit, bounded; any other
/// negative length is `DriverError::InvalidLength`. A null pointer is an empty
/// slice.
pub(super) unsafe fn read_wide_units(
    pointer: *const SQLWCHAR,
    length: SQLINTEGER,
) -> Result<Vec<SQLWCHAR>, DriverError> {
    // SAFETY: forwarded from the caller.
    unsafe { read_wide_units_with_cap(pointer, length, MAX_STRING_UNITS) }
}

/// Read wide statement text units with the statement-text cap.
///
/// The same rules as [`read_wide_units`], bounded by [`MAX_STATEMENT_UNITS`].
pub(super) unsafe fn read_statement_wide_units(
    pointer: *const SQLWCHAR,
    length: SQLINTEGER,
) -> Result<Vec<SQLWCHAR>, DriverError> {
    // SAFETY: forwarded from the caller.
    unsafe { read_wide_units_with_cap(pointer, length, MAX_STATEMENT_UNITS) }
}

/// Read a wide length/pointer pair from the application, bounded by `cap`
/// units.
///
/// An explicit length above `cap` is `DriverError::StringTooLong` without
/// reading the buffer; a `SQL_NTS` scan that reaches `cap` without a NUL is
/// `DriverError::StringTooLong` too.
unsafe fn read_wide_units_with_cap(
    pointer: *const SQLWCHAR,
    length: SQLINTEGER,
    cap: usize,
) -> Result<Vec<SQLWCHAR>, DriverError> {
    if pointer.is_null() {
        return Ok(Vec::new());
    }

    if length < 0 {
        if length != SQL_NTS as SQLINTEGER {
            return Err(DriverError::InvalidLength(length));
        }
        let mut len = 0usize;
        while len < cap {
            // SAFETY: the caller guarantees a readable NUL-terminated buffer.
            // `read_unaligned` tolerates a pointer that is not aligned for
            // `SQLWCHAR`; a zero-length `from_raw_parts` would still require it.
            if unsafe { pointer.add(len).read_unaligned() } == 0 {
                // SAFETY: `len` units precede the NUL.
                return Ok(unsafe { copy_app_wide(pointer, len) });
            }
            len += 1;
        }
        return Err(DriverError::StringTooLong);
    }

    let len = length as usize;
    if len > cap {
        return Err(DriverError::StringTooLong);
    }
    // SAFETY: the caller guarantees `length` readable units.
    Ok(unsafe { copy_app_wide(pointer, len) })
}

/// Read a wide length/pointer pair from the application.
///
/// The length is a `SQLWCHAR` (16-bit unit) count, per the Unicode entrypoint
/// convention. `SQL_NTS` scans to the first NUL unit, bounded; any other
/// negative length is `DriverError::InvalidLength`. A null pointer is an empty
/// string. The units are decoded as UTF-16LE; a lone surrogate is
/// `DriverError::InvalidUtf16` (`SQL_ERROR`/`22018` at the entrypoint).
pub(super) unsafe fn read_wide_string(
    pointer: *const SQLWCHAR,
    length: SQLINTEGER,
) -> Result<String, DriverError> {
    // SAFETY: forwarded from the caller.
    let units = unsafe { read_wide_units(pointer, length)? };
    String::from_utf16(&units).map_err(|_| DriverError::InvalidUtf16)
}

/// Quote a connection-string value when ODBC's grammar requires it.
///
/// Delegates to [`crate::connstr::quote_value`] so the entrypoints that
/// build a `DSN`/`UID`/`PWD` string and the DSN completion helper share one
/// rule: the full reference brace set plus leading/trailing blanks.
pub(super) fn quote_value(value: &str) -> String {
    crate::connstr::quote_value(value)
}

/// Copy a byte string into an ODBC output buffer, NUL-terminating it.
pub(super) unsafe fn write_bytes(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &[u8],
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }

    let full_length = source.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }

    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let copied = source.len().min(capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(source.as_ptr(), destination, copied);
        *destination.add(copied) = 0;
    }

    if copied < source.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

pub(super) unsafe fn write_output_string(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    let encoded = encode_ansi(source);
    // SAFETY: forwarded from the caller.
    unsafe { write_bytes(destination, buffer_length, &encoded, length_pointer) }
}

/// Copy an ANSI string into an ODBC output buffer whose length pointer is a
/// `SQLINTEGER`, keeping whole encoded characters on truncation.
///
/// This is the `SQLGetDescField` shape: `buffer_length` counts bytes, the full
/// untruncated byte count is written to `length_pointer` before any truncation
/// decision, and the copy keeps the longest prefix of whole characters whose
/// encoding fits in `buffer_length - 1` bytes. A null destination or a zero
/// length writes no text, and a negative length is `SQL_ERROR`.
pub(super) unsafe fn write_output_string_whole_chars(
    destination: *mut SQLCHAR,
    buffer_length: SQLINTEGER,
    source: &str,
    length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }
    let full = encode_ansi(source);
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe {
            length_pointer.write_unaligned(full.len().min(SQLINTEGER::MAX as usize) as SQLINTEGER)
        };
    }
    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let (encoded_prefix, fits) = encode_whole_char_prefix(source, capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(encoded_prefix.as_ptr(), destination, encoded_prefix.len());
        *destination.add(encoded_prefix.len()) = 0;
    }
    if fits {
        SQL_SUCCESS
    } else {
        SQL_SUCCESS_WITH_INFO
    }
}

/// Encode the longest prefix of whole characters of `source` whose encoding
/// fits in `capacity` bytes, returning the encoded bytes and whether the full
/// source fit.
///
/// Each character is encoded once, so the scan is O(n) in the source length.
fn encode_whole_char_prefix(source: &str, capacity: usize) -> (Vec<u8>, bool) {
    let mut copied = Vec::new();
    for character in source.chars() {
        let encoded = encode_ansi(&character.to_string());
        if copied.len() + encoded.len() > capacity {
            return (copied, false);
        }
        copied.extend_from_slice(&encoded);
    }
    (copied, true)
}

/// Copy diagnostic text into an ODBC output buffer whose length pair is
/// `SQLSMALLINT`, keeping whole encoded characters on truncation.
///
/// `buffer_length` counts bytes, the full untruncated encoded byte count
/// (capped at `SQLSMALLINT::MAX`) is written to `length_pointer` before any
/// truncation decision, and the copy keeps the longest prefix of whole
/// characters whose encoding fits in `buffer_length - 1` bytes. A null
/// destination or a zero length writes no text, and a negative length is
/// `SQL_ERROR`.
pub(super) unsafe fn write_output_string_whole_chars_short(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }
    let full = encode_ansi(source);
    let full_length = full.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }
    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let (copied, fits) = encode_whole_char_prefix(source, capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(copied.as_ptr(), destination, copied.len());
        *destination.add(copied.len()) = 0;
    }
    if fits {
        SQL_SUCCESS
    } else {
        SQL_SUCCESS_WITH_INFO
    }
}

/// Copy the `SQLGetDescRec` `SQL_DESC_NAME` field into an ANSI buffer whose
/// `BufferLength` and `StringLengthPtr` are `SQLSMALLINT`.
///
/// The untruncated byte count is written before any truncation decision. A
/// null destination writes no text and succeeds. A zero-length buffer writes no
/// text but warns `SQL_SUCCESS_WITH_INFO` when the field has text (the capture
/// treats `BufferLength` 0 as truncation), and a short buffer keeps the longest
/// whole-character prefix that fits in `BufferLength - 1` bytes. A negative
/// length is `SQL_ERROR`.
pub(super) unsafe fn write_desc_rec_name(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }
    let full = encode_ansi(source);
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe {
            length_pointer.write_unaligned(full.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT)
        };
    }
    if destination.is_null() {
        return SQL_SUCCESS;
    }
    if buffer_length == 0 {
        return if full.is_empty() {
            SQL_SUCCESS
        } else {
            SQL_SUCCESS_WITH_INFO
        };
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let (encoded_prefix, fits) = encode_whole_char_prefix(source, capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(encoded_prefix.as_ptr(), destination, encoded_prefix.len());
        *destination.add(encoded_prefix.len()) = 0;
    }
    if fits {
        SQL_SUCCESS
    } else {
        SQL_SUCCESS_WITH_INFO
    }
}

/// Copy the `SQLGetDescRecW` `SQL_DESC_NAME` field into a UTF-16LE buffer whose
/// `BufferLength` and `StringLengthPtr` are `SQLWCHAR` (16-bit unit) counts.
///
/// The untruncated unit count is written before any truncation decision. A null
/// destination writes no text and succeeds. A zero-length buffer writes no text
/// but warns `SQL_SUCCESS_WITH_INFO` when the field has text (matching the ANSI
/// shape). A short buffer keeps `BufferLength - 1` whole units; unlike
/// [`write_wide_output_string`], a truncation that straddles a surrogate pair
/// keeps the lone high surrogate (the capture is the oracle). An odd
/// `BufferLength` is a unit count and is tolerated. A negative length is
/// `SQL_ERROR`.
pub(super) unsafe fn write_desc_rec_name_wide(
    destination: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }
    let encoded: Vec<SQLWCHAR> = source.encode_utf16().collect();
    let full_length = encoded.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }
    if destination.is_null() {
        return SQL_SUCCESS;
    }
    if buffer_length == 0 {
        return if encoded.is_empty() {
            SQL_SUCCESS
        } else {
            SQL_SUCCESS_WITH_INFO
        };
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let copied = encoded.len().min(capacity);
    // SAFETY: the caller guarantees `buffer_length` writable units.
    unsafe { write_app_wide(destination, &encoded, copied) };
    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

/// Copy a wide string into an ODBC output buffer, NUL-terminating it.
///
/// `buffer_length` is a `SQLWCHAR` (16-bit unit) count. The full unit count is
/// written to `length_pointer` before any truncation decision. A null
/// destination or a zero length writes no text. Truncation is pair-safe: a cut
/// between a high and low surrogate backs off one unit rather than splitting
/// the pair, and still reports `SQL_SUCCESS_WITH_INFO`.
pub(super) unsafe fn write_wide_output_string(
    destination: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }

    let encoded: Vec<SQLWCHAR> = source.encode_utf16().collect();
    let full_length = encoded.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }

    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let mut copied = encoded.len().min(capacity);
    // Do not split a UTF-16 surrogate pair: if the copy would end on the high
    // half of a pair, drop that unit too.
    if copied < encoded.len()
        && copied > 0
        && (0xD800..=0xDBFF).contains(&encoded[copied - 1])
        && (0xDC00..=0xDFFF).contains(&encoded[copied])
    {
        copied -= 1;
    }
    // SAFETY: the caller guarantees `buffer_length` writable units.
    unsafe { write_app_wide(destination, &encoded, copied) };

    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

/// Copy a UTF-16LE string into an ODBC output buffer whose length is counted
/// in **bytes**, keeping whole units on truncation.
///
/// This is the `SQLGetDescFieldW` shape: `buffer_length` is the size of the
/// UTF-16LE buffer in bytes, the full untruncated byte count (excluding the
/// two-byte NUL) is written to `length_pointer` before any truncation decision,
/// and the copy keeps `floor((buffer_length - 2) / 2)` whole units. Unlike
/// [`write_wide_output_string_bytes`] an odd `buffer_length` is treated as a
/// byte count, and the copy does not back off a surrogate pair, so the last
/// copied unit may be a lone high surrogate (the capture is the oracle). A null
/// destination or a zero length writes no text, and a negative length is
/// `SQL_ERROR`.
pub(super) unsafe fn write_wide_output_string_bytes_whole_units(
    destination: *mut SQLWCHAR,
    buffer_length: SQLINTEGER,
    source: &str,
    length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }

    let unit_bytes = std::mem::size_of::<SQLWCHAR>();
    let encoded: Vec<SQLWCHAR> = source.encode_utf16().collect();
    let full_length = encoded
        .len()
        .saturating_mul(unit_bytes)
        .min(SQLINTEGER::MAX as usize) as SQLINTEGER;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }

    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    // One unit is reserved for the NUL terminator; an odd length keeps the
    // trailing byte unused.
    let capacity_bytes = buffer_length.saturating_sub(unit_bytes as SQLINTEGER);
    let capacity = (capacity_bytes / unit_bytes as SQLINTEGER) as usize;
    let copied = encoded.len().min(capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes. A copied
    // unit and the NUL unit fit whenever `buffer_length >= unit_bytes`; a
    // one-byte buffer has no room for either and is left untouched.
    unsafe {
        if buffer_length >= unit_bytes as SQLINTEGER {
            write_app_wide(destination, &encoded, copied);
        }
    }

    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

/// Copy a wide string into an ODBC output buffer whose length is counted in
/// **bytes**, NUL-terminating it.
///
/// This is the `SQLColAttributeW` form of [`write_wide_output_string`]:
/// `buffer_length` is the size of the UTF-16LE buffer in bytes and must be
/// non-negative and even; a negative or odd value is `SQL_ERROR` with nothing
/// written. The full untruncated byte count (excluding the two-byte NUL) is
/// written to `length_pointer` before any truncation decision, capped at
/// `SQLSMALLINT::MAX`. A null destination or a zero length writes no text.
/// Truncation copies at most `buffer_length - 2` bytes of whole units, backs
/// off rather than split a surrogate pair, and still reports
/// `SQL_SUCCESS_WITH_INFO`.
pub(super) unsafe fn write_wide_output_string_bytes(
    destination: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 || buffer_length % 2 != 0 {
        return SQL_ERROR;
    }

    let unit_bytes = std::mem::size_of::<SQLWCHAR>();
    let encoded: Vec<SQLWCHAR> = source.encode_utf16().collect();
    let full_length = encoded
        .len()
        .saturating_mul(unit_bytes)
        .min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; unaligned writes tolerate a
        // length pointer that is not naturally aligned.
        unsafe { length_pointer.write_unaligned(full_length) };
    }

    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    // An even buffer leaves one whole unit for the NUL terminator.
    let capacity = (buffer_length as usize - unit_bytes) / unit_bytes;
    let mut copied = encoded.len().min(capacity);
    // Do not split a UTF-16 surrogate pair: if the copy would end on the high
    // half of a pair, drop that unit too.
    if copied < encoded.len()
        && copied > 0
        && (0xD800..=0xDBFF).contains(&encoded[copied - 1])
        && (0xDC00..=0xDFFF).contains(&encoded[copied])
    {
        copied -= 1;
    }
    // SAFETY: the caller guarantees `buffer_length` writable bytes, so
    // `copied` units plus the terminating NUL unit fit.
    unsafe { write_app_wide(destination, &encoded, copied) };

    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::statement_text::STATEMENT_HEADROOM;

    #[test]
    fn nts_reads_up_to_the_nul() {
        let text = b"DSN=mock;UID=user\0";
        let value = unsafe { read_string(text.as_ptr(), SQL_NTS as SQLINTEGER) }.expect("read");
        assert_eq!(value, "DSN=mock;UID=user");
    }

    #[test]
    fn explicit_length_is_honoured() {
        let text = b"abcdef\0";
        let value = unsafe { read_string(text.as_ptr(), 3) }.expect("read");
        assert_eq!(value, "abc");
    }

    #[test]
    fn null_pointer_is_an_empty_string() {
        let value = unsafe { read_string(std::ptr::null(), SQL_NTS as SQLINTEGER) }.expect("read");
        assert!(value.is_empty());
    }

    #[test]
    fn explicit_lengths_above_i16_max_are_accepted() {
        let text = vec![b'a'; 40_000];
        let bytes = unsafe { read_bytes(text.as_ptr(), 40_000) }.expect("read bytes");
        assert_eq!(bytes, text);

        let value = unsafe { read_string(text.as_ptr(), 40_000) }.expect("read string");
        assert_eq!(value.len(), 40_000);
    }

    #[test]
    fn negative_length_other_than_nts_is_rejected() {
        let text = b"abc\0";
        let result = unsafe { read_bytes(text.as_ptr(), -5) };
        assert!(matches!(result, Err(DriverError::InvalidLength(-5))));
    }

    #[test]
    fn output_buffer_is_truncated_with_info() {
        let mut buffer = [0xFFu8; 8];
        let mut length: SQLSMALLINT = 0;
        let return_code = unsafe {
            write_output_string(buffer.as_mut_ptr(), 8, "DSN=a;UID=u;PWD=p;", &mut length)
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length as usize, "DSN=a;UID=u;PWD=p;".len());
        assert_eq!(&buffer[..7], b"DSN=a;U");
        assert_eq!(buffer[7], 0);
    }

    #[test]
    fn output_buffer_reports_full_length() {
        let mut buffer = [0u8; 64];
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_output_string(buffer.as_mut_ptr(), 64, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
        assert_eq!(&buffer[..4], b"abc\0");
    }

    #[test]
    fn null_output_buffer_is_tolerated() {
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_output_string(std::ptr::null_mut(), 0, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
    }

    #[test]
    fn connection_values_are_braced_when_needed() {
        assert_eq!(quote_value("plain"), "plain");
        assert_eq!(quote_value("a;b"), "{a;b}");
        assert_eq!(quote_value("a}b"), "{a}}b}");
        assert_eq!(quote_value(" padded "), "{ padded }");
    }

    #[test]
    fn connection_values_use_the_reference_grammar_through_the_ffi_helper() {
        // The wider reference set (`[]{}(),;?*=!@`, plus blanks) is shared with
        // `setup_engine::dsn::quote_value`; `[` and `,` were previously left bare.
        assert_eq!(quote_value("a[b"), "{a[b}");
        assert_eq!(quote_value("a,b"), "{a,b}");
        assert_eq!(quote_value("a!b"), "{a!b}");
        assert_eq!(quote_value("a@b"), "{a@b}");
    }

    #[test]
    fn negative_output_buffer_length_is_an_error() {
        let mut buffer = [0u8; 8];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_output_string(buffer.as_mut_ptr(), -1, "abc", &mut length) },
            SQL_ERROR
        );
    }

    #[test]
    fn wide_nts_reads_up_to_the_nul() {
        let text: Vec<SQLWCHAR> = "DSN=mock;UID=user\0".encode_utf16().collect();
        let value =
            unsafe { read_wide_string(text.as_ptr(), SQL_NTS as SQLINTEGER) }.expect("read");
        assert_eq!(value, "DSN=mock;UID=user");
    }

    #[test]
    fn wide_explicit_length_is_honoured() {
        let text: Vec<SQLWCHAR> = "abcdef\0".encode_utf16().collect();
        let value = unsafe { read_wide_string(text.as_ptr(), 3) }.expect("read");
        assert_eq!(value, "abc");
    }

    #[test]
    fn wide_null_pointer_is_an_empty_string() {
        let value =
            unsafe { read_wide_string(std::ptr::null(), SQL_NTS as SQLINTEGER) }.expect("read");
        assert!(value.is_empty());
    }

    #[test]
    fn wide_explicit_lengths_above_i16_max_are_accepted() {
        let text = vec![b'a' as SQLWCHAR; 40_000];
        let value = unsafe { read_wide_string(text.as_ptr(), 40_000) }.expect("read");
        assert_eq!(value.len(), 40_000);
        assert!(value.chars().all(|character| character == 'a'));
    }

    #[test]
    fn wide_negative_length_other_than_nts_is_rejected() {
        let text: Vec<SQLWCHAR> = "abc\0".encode_utf16().collect();
        let result = unsafe { read_wide_string(text.as_ptr(), -5) };
        assert!(matches!(result, Err(DriverError::InvalidLength(-5))));
    }

    #[test]
    fn wide_lone_surrogates_are_rejected() {
        let cases: [&[SQLWCHAR]; 4] = [
            // Lone high surrogate followed by a non-low unit.
            &[0xD800, b'a' as SQLWCHAR],
            // Lone high surrogate at the end of the input.
            &[b'a' as SQLWCHAR, 0xD800],
            // Lone low surrogate.
            &[0xDC00],
            // Unpaired high surrogate followed by another high surrogate.
            &[0xD800, 0xD800],
        ];
        for units in cases {
            let result = unsafe { read_wide_string(units.as_ptr(), units.len() as SQLINTEGER) };
            assert!(result.is_err(), "lone surrogate accepted: {units:?}");
        }
    }

    #[test]
    fn wide_valid_surrogate_pair_decodes() {
        let text = "😀";
        let units: Vec<SQLWCHAR> = text.encode_utf16().collect();
        assert_eq!(units.len(), 2);
        let value = unsafe { read_wide_string(units.as_ptr(), units.len() as SQLINTEGER) }
            .expect("valid pair");
        assert_eq!(value, text);
    }

    #[test]
    fn wide_output_buffer_is_truncated_with_info() {
        let mut buffer = [0xFFFFu16; 8];
        let mut length: SQLSMALLINT = 0;
        let return_code = unsafe {
            write_wide_output_string(buffer.as_mut_ptr(), 8, "DSN=a;UID=u;PWD=p;", &mut length)
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length as usize, "DSN=a;UID=u;PWD=p;".encode_utf16().count());
        let expected: Vec<SQLWCHAR> = "DSN=a;U".encode_utf16().collect();
        assert_eq!(&buffer[..7], expected.as_slice());
        assert_eq!(buffer[7], 0);
    }

    #[test]
    fn wide_output_buffer_reports_full_length() {
        let mut buffer = [0u16; 64];
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_wide_output_string(buffer.as_mut_ptr(), 64, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
        assert_eq!(
            &buffer[..4],
            &[b'a' as SQLWCHAR, b'b' as SQLWCHAR, b'c' as SQLWCHAR, 0]
        );
    }

    #[test]
    fn wide_null_output_buffer_is_tolerated() {
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_wide_output_string(std::ptr::null_mut(), 0, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
    }

    #[test]
    fn wide_negative_output_buffer_length_is_an_error() {
        let mut buffer = [0u16; 8];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_wide_output_string(buffer.as_mut_ptr(), -1, "abc", &mut length) },
            SQL_ERROR
        );
    }

    #[test]
    fn wide_non_ascii_round_trips() {
        let text: Vec<SQLWCHAR> = "DSN=café;\0".encode_utf16().collect();
        let value =
            unsafe { read_wide_string(text.as_ptr(), SQL_NTS as SQLINTEGER) }.expect("read");
        assert_eq!(value, "DSN=café;");

        let mut buffer = [0u16; 16];
        let mut length: SQLSMALLINT = 0;
        let return_code = unsafe {
            write_wide_output_string(
                buffer.as_mut_ptr(),
                buffer.len() as SQLSMALLINT,
                &value,
                &mut length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 9);
        assert_eq!(&buffer[..9], &text[..9]);
        assert_eq!(buffer[9], 0);
    }

    #[test]
    fn wide_length_is_counted_in_wchar_units_not_bytes() {
        let text = "DSN=😀;";
        // UTF-8 is 9 bytes, but the entrypoint counts 7 WCHAR units (the emoji
        // is a surrogate pair).
        assert_eq!(text.len(), 9);
        assert_eq!(text.encode_utf16().count(), 7);

        let units: Vec<SQLWCHAR> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let value = unsafe { read_wide_string(units.as_ptr(), 7) }.expect("read");
        assert_eq!(value, text);
    }

    #[test]
    fn wide_truncation_does_not_split_a_surrogate_pair() {
        let source = "a😀b";
        let units: Vec<SQLWCHAR> = source.encode_utf16().collect();
        assert_eq!(units.len(), 4);

        // A naive two-unit copy would end on the high surrogate; back off to one
        // unit and still report truncation.
        let mut buffer = [0xFFFFu16; 3];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_wide_output_string(buffer.as_mut_ptr(), 3, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 4);
        assert_eq!(buffer, [b'a' as SQLWCHAR, 0, 0xFFFF]);

        // `BufferLength` 1 loses the high surrogate alone; still a warning.
        let mut tiny = [0xFFFFu16; 1];
        assert_eq!(
            unsafe { write_wide_output_string(tiny.as_mut_ptr(), 1, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(tiny, [0]);
        assert_eq!(length, 4);
    }

    #[test]
    fn wide_byte_counted_buffer_reports_bytes_and_truncates() {
        let source = "customer_id";
        let mut buffer = [0xABCDu16; 16];
        let mut length: SQLSMALLINT = 0;

        // A six-byte buffer keeps `BufferLength - 2` = four bytes of whole units
        // ("cu"), writes a NUL, and reports the 22-byte untruncated length.
        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 6, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 22);
        assert_eq!(&buffer[..3], &[b'c' as SQLWCHAR, b'u' as SQLWCHAR, 0]);

        // Twenty-two bytes still leave only ten units, so it truncates; 24 fits.
        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 22, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &buffer[..11],
            &"customer_i".encode_utf16().chain([0]).collect::<Vec<_>>()
        );
        assert_eq!(length, 22);

        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 24, source, &mut length) },
            SQL_SUCCESS
        );
        assert_eq!(
            &buffer[..12],
            "customer_id"
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>()
                .as_slice()
        );
        assert_eq!(length, 22);
    }

    #[test]
    fn wide_byte_counted_buffer_rejects_negative_and_odd_lengths() {
        let mut buffer = [0xABCDu16; 8];
        let mut length: SQLSMALLINT = -7;
        for bad in [-2, -1, 1, 3, 7] {
            assert_eq!(
                unsafe {
                    write_wide_output_string_bytes(buffer.as_mut_ptr(), bad, "abc", &mut length)
                },
                SQL_ERROR
            );
            assert_eq!(length, -7);
            assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        }
    }

    #[test]
    fn wide_byte_counted_truncation_does_not_split_a_surrogate_pair() {
        let source = "a😀b";
        // Four units (eight bytes); a two-byte buffer holds only the NUL. The
        // allocation is sized for the largest buffer length used below.
        let mut buffer = [0xFFFFu16; 3];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 2, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 8);
        assert_eq!(&buffer[..2], &[0, 0xFFFF]);

        // Six bytes leave room for two units: `a` plus the high surrogate is
        // split, so only `a` survives.
        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 6, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&buffer[..3], &[b'a' as SQLWCHAR, 0, 0xFFFF]);
    }

    #[test]
    fn wide_byte_counted_null_or_empty_writes_no_text() {
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_wide_output_string_bytes(std::ptr::null_mut(), 64, "abc", &mut length) },
            SQL_SUCCESS
        );
        assert_eq!(length, 6);

        let mut buffer = [0xABCDu16; 4];
        assert_eq!(
            unsafe { write_wide_output_string_bytes(buffer.as_mut_ptr(), 0, "abc", &mut length) },
            SQL_SUCCESS
        );
        assert_eq!(length, 6);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
    }

    #[test]
    fn desc_rec_name_wide_counts_units_and_warns_on_truncation() {
        let mut buffer = [0u16; 8];
        let mut length: SQLSMALLINT = 0;

        // Six SQLWCHAR units for "café😀"; four units keep three ("cus").
        assert_eq!(
            unsafe { write_desc_rec_name_wide(buffer.as_mut_ptr(), 4, "café😀", &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 6);
        assert_eq!(
            &buffer[..4],
            &[b'c' as SQLWCHAR, b'a' as SQLWCHAR, b'f' as SQLWCHAR, 0]
        );

        // A unit count, not a byte count: seven units keep six ("custom").
        assert_eq!(
            unsafe { write_desc_rec_name_wide(buffer.as_mut_ptr(), 7, "customer_id", &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 11);
        assert_eq!(
            &buffer[..7],
            "custom"
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>()
                .as_slice()
        );

        // A null name still reports the untruncated unit count.
        assert_eq!(
            unsafe {
                write_desc_rec_name_wide(std::ptr::null_mut(), 256, "customer_id", &mut length)
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 11);

        // Zero and negative lengths: zero warns, negative is an error.
        buffer.fill(0xABCD);
        assert_eq!(
            unsafe { write_desc_rec_name_wide(buffer.as_mut_ptr(), 0, "customer_id", &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 11);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            unsafe {
                write_desc_rec_name_wide(buffer.as_mut_ptr(), -1, "customer_id", &mut length)
            },
            SQL_ERROR
        );
    }

    #[test]
    fn desc_rec_name_wide_splits_a_straddling_surrogate_pair() {
        let source = "😀ab";
        assert_eq!(source.encode_utf16().count(), 4);

        // Two units hold the lone high surrogate; the full count is four.
        let mut buffer = [0xFFFFu16; 3];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_desc_rec_name_wide(buffer.as_mut_ptr(), 2, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 4);
        assert_eq!(buffer, [0xD83D, 0, 0xFFFF]);
    }

    #[test]
    fn wide_whole_unit_buffer_reports_bytes_and_keeps_whole_units() {
        let mut buffer = [0xABCDu16; 16];
        let mut length: SQLINTEGER = 0;

        // Eight bytes hold three units plus the NUL and report 16 bytes.
        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    buffer.as_mut_ptr(),
                    8,
                    "nvarchar",
                    &mut length,
                )
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 16);
        assert_eq!(
            &buffer[..4],
            &[b'n' as SQLWCHAR, b'v' as SQLWCHAR, b'a' as SQLWCHAR, 0]
        );

        // An odd seven-byte length keeps two whole units and reports truncation.
        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    buffer.as_mut_ptr(),
                    7,
                    "nvarchar",
                    &mut length,
                )
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 16);
        assert_eq!(&buffer[..3], &[b'n' as SQLWCHAR, b'v' as SQLWCHAR, 0]);
    }

    #[test]
    fn wide_whole_unit_buffer_splits_a_surrogate_pair() {
        let source = "😀ab";
        let units: Vec<SQLWCHAR> = source.encode_utf16().collect();
        assert_eq!(units.len(), 4);

        // Four bytes hold one unit: the high surrogate survives alone, exactly
        // as the capture shows, and the byte length is the full eight.
        let mut buffer = [0xFFFFu16; 3];
        let mut length: SQLINTEGER = 0;
        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    buffer.as_mut_ptr(),
                    4,
                    source,
                    &mut length,
                )
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 8);
        assert_eq!(buffer, [0xD83D, 0, 0xFFFF]);
    }

    #[test]
    fn wide_whole_unit_buffer_handles_null_and_negative() {
        let mut length: SQLINTEGER = 0;
        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    std::ptr::null_mut(),
                    64,
                    "abc",
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 6);

        let mut buffer = [0xABCDu16; 4];
        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    buffer.as_mut_ptr(),
                    0,
                    "abc",
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 6);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));

        assert_eq!(
            unsafe {
                write_wide_output_string_bytes_whole_units(
                    buffer.as_mut_ptr(),
                    -1,
                    "abc",
                    &mut length,
                )
            },
            SQL_ERROR
        );
    }

    #[test]
    fn diagnostic_text_writer_keeps_whole_characters() {
        let multibyte = '\u{6F22}';
        let char_bytes = encode_ansi(&multibyte.to_string());
        let source = format!("ab{multibyte}cd");
        let full = encode_ansi(&source);

        let mut buffer = [0xAAu8; 32];
        let mut length: SQLSMALLINT = -1;
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(
                    buffer.as_mut_ptr(),
                    buffer.len() as SQLSMALLINT,
                    &source,
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length as usize, full.len());
        assert_eq!(&buffer[..full.len()], full.as_slice());
        assert_eq!(buffer[full.len()], 0);

        // One byte short of the multibyte character keeps the whole prefix.
        let mut buffer = [0xAAu8; 32];
        let mut length: SQLSMALLINT = -1;
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(
                    buffer.as_mut_ptr(),
                    (2 + char_bytes.len()) as SQLSMALLINT,
                    &source,
                    &mut length,
                )
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length as usize, full.len());
        assert_eq!(&buffer[..2], b"ab");
        if char_bytes.len() >= 2 {
            assert_eq!(buffer[2], 0, "no dangling lead byte is copied");
        }

        // The full encoded length is reported before any truncation, capped
        // at SQLSMALLINT::MAX.
        let mut length: SQLSMALLINT = -1;
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(std::ptr::null_mut(), 64, "abc", &mut length)
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 3);
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(
                    std::ptr::null_mut(),
                    64,
                    &"x".repeat(40_000),
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length, SQLSMALLINT::MAX);

        let mut buffer = [0xAAu8; 8];
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(buffer.as_mut_ptr(), 0, "abc", &mut length)
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 3);
        assert_eq!(buffer, [0xAAu8; 8]);

        let mut length: SQLSMALLINT = -1;
        assert_eq!(
            unsafe {
                write_output_string_whole_chars_short(buffer.as_mut_ptr(), -1, "abc", &mut length)
            },
            SQL_ERROR
        );
        assert_eq!(length, -1);
        assert_eq!(buffer, [0xAAu8; 8]);
    }

    #[test]
    fn desc_rec_name_truncates_and_zero_length_warns() {
        let mut buffer = [0u8; 8];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_desc_rec_name(buffer.as_mut_ptr(), 4, "customer_id", &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&buffer[..4], b"cus\0");
        assert_eq!(length, 11);

        buffer.fill(0xAA);
        assert_eq!(
            unsafe { write_desc_rec_name(buffer.as_mut_ptr(), 0, "customer_id", &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 11);
        assert!(buffer.iter().all(|&byte| byte == 0xAA));

        assert_eq!(
            unsafe { write_desc_rec_name(std::ptr::null_mut(), 256, "customer_id", &mut length,) },
            SQL_SUCCESS
        );
        assert_eq!(length, 11);

        assert_eq!(
            unsafe { write_desc_rec_name(buffer.as_mut_ptr(), -1, "customer_id", &mut length) },
            SQL_ERROR
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn whole_char_writers_scan_long_multibyte_sources() {
        // A long multi-byte source exercises the growing-prefix scan in both
        // `write_output_string_whole_chars` (`SQLINTEGER` length) and
        // `write_desc_rec_name` (`SQLSMALLINT` length). Expected bytes come
        // from `encode_ansi`, so the test holds for any active code page:
        // single-byte, DBCS, or UTF-8.
        let multibyte = '\u{6F22}';
        let char_bytes = encode_ansi(&multibyte.to_string());
        let mut source = String::new();
        for index in 0..512 {
            source.push_str(if index % 2 == 0 { "customer" } else { "column" });
            source.push(multibyte);
            source.push_str("name");
        }
        source.push(multibyte);
        let full = encode_ansi(&source);
        assert!(
            full.len() > 2_000,
            "source should be long: {} bytes",
            full.len()
        );
        assert!(
            full.len() + 8 <= SQLSMALLINT::MAX as usize,
            "encoded length must fit SQLSMALLINT: {}",
            full.len()
        );

        fn expected_whole_char_prefix(source: &str, capacity: usize) -> (Vec<u8>, bool) {
            let mut prefix = Vec::new();
            for character in source.chars() {
                let encoded = encode_ansi(&character.to_string());
                if prefix.len() + encoded.len() > capacity {
                    return (prefix, false);
                }
                prefix.extend_from_slice(&encoded);
            }
            (prefix, true)
        }

        // Truncating capacities: one byte short of the exact fit, half the
        // encoded length, and (when the character is multi-byte) a cut inside
        // the final character.
        let mut capacities = vec![full.len() - 1, full.len() / 2];
        if char_bytes.len() >= 2 {
            capacities.push(full.len() - char_bytes.len() + 1);
        }

        // `write_output_string_whole_chars`: exact fit, buffer_length =
        // encoded_len + 1.
        let mut buffer = vec![0xAAu8; full.len() + 8];
        let mut length: SQLINTEGER = -1;
        assert_eq!(
            unsafe {
                write_output_string_whole_chars(
                    buffer.as_mut_ptr(),
                    (full.len() + 1) as SQLINTEGER,
                    &source,
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length as usize, full.len());
        assert_eq!(&buffer[..full.len()], full.as_slice());
        assert_eq!(buffer[full.len()], 0);
        assert!(buffer[full.len() + 1..].iter().all(|&byte| byte == 0xAA));

        for &capacity in &capacities {
            let (expected, fits) = expected_whole_char_prefix(&source, capacity);
            assert!(!fits, "capacity {capacity} must truncate");
            let buffer_length = capacity + 1;
            let mut buffer = vec![0xAAu8; buffer_length + 8];
            let mut length: SQLINTEGER = -1;
            let return_code = unsafe {
                write_output_string_whole_chars(
                    buffer.as_mut_ptr(),
                    buffer_length as SQLINTEGER,
                    &source,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO, "capacity {capacity}");
            assert_eq!(
                length as usize,
                full.len(),
                "full length at capacity {capacity}"
            );
            assert_eq!(
                &buffer[..expected.len()],
                expected.as_slice(),
                "whole-char prefix at capacity {capacity}"
            );
            assert_eq!(buffer[expected.len()], 0, "NUL at capacity {capacity}");
            assert!(
                buffer[expected.len() + 1..]
                    .iter()
                    .all(|&byte| byte == 0xAA)
            );
        }

        // `write_desc_rec_name`: exact fit, buffer_length = encoded_len + 1.
        let mut buffer = vec![0xAAu8; full.len() + 8];
        let mut length: SQLSMALLINT = -1;
        assert_eq!(
            unsafe {
                write_desc_rec_name(
                    buffer.as_mut_ptr(),
                    (full.len() + 1) as SQLSMALLINT,
                    &source,
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length as usize, full.len());
        assert_eq!(&buffer[..full.len()], full.as_slice());
        assert_eq!(buffer[full.len()], 0);
        assert!(buffer[full.len() + 1..].iter().all(|&byte| byte == 0xAA));

        for &capacity in &capacities {
            let (expected, fits) = expected_whole_char_prefix(&source, capacity);
            assert!(!fits, "capacity {capacity} must truncate");
            let buffer_length = capacity + 1;
            let mut buffer = vec![0xAAu8; buffer_length + 8];
            let mut length: SQLSMALLINT = -1;
            let return_code = unsafe {
                write_desc_rec_name(
                    buffer.as_mut_ptr(),
                    buffer_length as SQLSMALLINT,
                    &source,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO, "capacity {capacity}");
            assert_eq!(
                length as usize,
                full.len(),
                "full length at capacity {capacity}"
            );
            assert_eq!(
                &buffer[..expected.len()],
                expected.as_slice(),
                "whole-char prefix at capacity {capacity}"
            );
            assert_eq!(buffer[expected.len()], 0, "NUL at capacity {capacity}");
            assert!(
                buffer[expected.len() + 1..]
                    .iter()
                    .all(|&byte| byte == 0xAA)
            );
        }
    }

    #[test]
    fn statement_text_caps_derive_from_the_message_bound() {
        assert_eq!(STATEMENT_HEADROOM, 65_536);
        assert_eq!(MAX_STATEMENT_BYTES, 67_043_328);
        assert_eq!(MAX_STATEMENT_UNITS, 33_521_664);
        assert_eq!(
            MAX_STATEMENT_BYTES,
            crate::ipc::grpc::MAX_MESSAGE_SIZE - STATEMENT_HEADROOM
        );
    }

    #[test]
    fn statement_bytes_explicit_length_above_cap_is_rejected_without_reading() {
        let tiny = [b'a'; 1];
        let result = unsafe { read_bytes_with_cap(tiny.as_ptr(), 9, 8) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
        let result = unsafe { read_statement_bytes(tiny.as_ptr(), MAX_STATEMENT_BYTES as i32 + 1) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
    }

    #[test]
    fn statement_bytes_nts_scan_reaching_cap_is_rejected() {
        let unterminated = [b'a'; 4];
        let result =
            unsafe { read_bytes_with_cap(unterminated.as_ptr(), SQL_NTS as SQLINTEGER, 4) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
    }

    #[test]
    fn statement_bytes_nts_scan_finds_nul_before_cap() {
        let text = b"abc\0";
        let value =
            unsafe { read_bytes_with_cap(text.as_ptr(), SQL_NTS as SQLINTEGER, 8) }.expect("read");
        assert_eq!(value, b"abc");
    }

    #[test]
    fn statement_bytes_explicit_length_at_cap_succeeds() {
        let text = b"abcd";
        let value = unsafe { read_bytes_with_cap(text.as_ptr(), 4, 4) }.expect("read");
        assert_eq!(value, b"abcd");
    }

    #[test]
    fn statement_bytes_negative_length_other_than_nts_is_invalid() {
        let text = b"abc\0";
        let result = unsafe { read_bytes_with_cap(text.as_ptr(), -5, 8) };
        assert!(matches!(result, Err(DriverError::InvalidLength(-5))));
    }

    #[test]
    fn statement_bytes_null_pointer_is_empty() {
        let value = unsafe { read_bytes_with_cap(std::ptr::null(), SQL_NTS as SQLINTEGER, 8) }
            .expect("read");
        assert!(value.is_empty());
    }

    #[test]
    fn statement_wide_units_explicit_length_above_cap_is_rejected_without_reading() {
        let tiny = [b'a' as SQLWCHAR; 1];
        let result = unsafe { read_wide_units_with_cap(tiny.as_ptr(), 9, 8) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
        let result =
            unsafe { read_statement_wide_units(tiny.as_ptr(), MAX_STATEMENT_UNITS as i32 + 1) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
    }

    #[test]
    fn statement_wide_units_nts_scan_reaching_cap_is_rejected() {
        let unterminated = [b'a' as SQLWCHAR; 4];
        let result =
            unsafe { read_wide_units_with_cap(unterminated.as_ptr(), SQL_NTS as SQLINTEGER, 4) };
        assert!(matches!(result, Err(DriverError::StringTooLong)));
    }

    #[test]
    fn statement_wide_units_nts_scan_finds_nul_before_cap() {
        let text: Vec<SQLWCHAR> = "abc\0".encode_utf16().collect();
        let value = unsafe { read_wide_units_with_cap(text.as_ptr(), SQL_NTS as SQLINTEGER, 8) }
            .expect("read");
        assert_eq!(value, "abc".encode_utf16().collect::<Vec<_>>());
    }

    #[test]
    fn statement_wide_units_explicit_length_at_cap_succeeds() {
        let text: Vec<SQLWCHAR> = "abcd".encode_utf16().collect();
        let value = unsafe { read_wide_units_with_cap(text.as_ptr(), 4, 4) }.expect("read");
        assert_eq!(value, text);
    }

    #[test]
    fn statement_wide_units_negative_length_other_than_nts_is_invalid() {
        let text: Vec<SQLWCHAR> = "abc\0".encode_utf16().collect();
        let result = unsafe { read_wide_units_with_cap(text.as_ptr(), -5, 8) };
        assert!(matches!(result, Err(DriverError::InvalidLength(-5))));
    }

    #[test]
    fn statement_wide_units_null_pointer_is_empty() {
        let value = unsafe { read_wide_units_with_cap(std::ptr::null(), SQL_NTS as SQLINTEGER, 8) }
            .expect("read");
        assert!(value.is_empty());
    }

    #[test]
    fn browse_connect_string_lengths_use_shared_helpers() {
        // Shared ANSI reader: SQL_NTS, explicit prefix, and null.
        let text = b"DSN=mock;UID=u\0";
        assert_eq!(
            unsafe { read_string(text.as_ptr(), SQL_NTS as SQLINTEGER) }.expect("NTS"),
            "DSN=mock;UID=u"
        );
        assert_eq!(
            unsafe { read_string(text.as_ptr(), 4) }.expect("prefix"),
            "DSN="
        );
        let empty = unsafe { read_string(std::ptr::null(), SQL_NTS as SQLINTEGER) }.expect("null");
        assert!(empty.is_empty());

        // Shared wide reader: unit counts and SQL_NTS.
        let wide: Vec<SQLWCHAR> = "SERVER=db\0".encode_utf16().collect();
        assert_eq!(
            unsafe { read_wide_string(wide.as_ptr(), 6) }.expect("prefix"),
            "SERVER"
        );
        assert_eq!(
            unsafe { read_wide_string(wide.as_ptr(), SQL_NTS as SQLINTEGER) }.expect("NTS"),
            "SERVER=db"
        );

        // Shared ANSI writer: full byte length and truncation warning.
        let mut ansi = [0xFFu8; 6];
        let mut length: SQLSMALLINT = 0;
        let source = "SERVER:Server={db1,db2};";
        assert_eq!(
            unsafe { write_output_string(ansi.as_mut_ptr(), 6, source, &mut length) },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length as usize, source.len());
        assert_eq!(&ansi[..5], &source.as_bytes()[..5]);
        assert_eq!(ansi[5], 0);

        // Zero length is the no-output-buffer form: no text, full length.
        let mut untouched = [0xAAu8; 8];
        assert_eq!(
            unsafe { write_output_string(untouched.as_mut_ptr(), 0, source, &mut length,) },
            SQL_SUCCESS
        );
        assert_eq!(length as usize, source.len());
        assert!(untouched.iter().all(|byte| *byte == 0xAA));

        // Shared wide writer: pair-safe truncation and full unit count.
        let mut wide_out = [0xFFFFu16; 2];
        let mut wide_length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe {
                write_wide_output_string(wide_out.as_mut_ptr(), 2, "\u{1F600}ab", &mut wide_length)
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_length, 4);
        assert_eq!(wide_out, [0, 0xFFFF]);

        let mut wide_pair = [0xFFFFu16; 3];
        assert_eq!(
            unsafe {
                write_wide_output_string(wide_pair.as_mut_ptr(), 3, "\u{1F600}ab", &mut wide_length)
            },
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_length, 4);
        assert_eq!(
            &wide_pair[..3],
            &[0xD83D, 0xDE00, 0],
            "the pair is kept whole"
        );
    }

    fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
        assert!(storage.len() >= std::mem::size_of::<T>() + 1);
        let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
        unsafe { ptr.write_unaligned(init) };
        ptr
    }

    #[test]
    fn length_pointer_and_wide_nts_tolerate_unaligned_app_pointers() {
        let mut length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let length = unaligned_ptr::<SQLSMALLINT>(&mut length_buf, -1);
        let mut buffer = [0u8; 16];
        // SAFETY: `length` is a writable offset-1 SQLSMALLINT; `buffer` holds
        // 16 bytes.
        let return_code = unsafe { write_output_string(buffer.as_mut_ptr(), 16, "abc", length) };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe { assert_eq!(length.read_unaligned(), 3) };
        assert_eq!(&buffer[..4], b"abc\0");

        let units: Vec<SQLWCHAR> = "DSN=mock\0".encode_utf16().collect();
        let byte_len = units.len() * std::mem::size_of::<SQLWCHAR>();
        let mut wide_buf = vec![0u8; byte_len + 1];
        // SAFETY: `wide_buf[1..]` is sized for the UTF-16 units.
        unsafe {
            std::ptr::copy_nonoverlapping(
                units.as_ptr().cast::<u8>(),
                wide_buf.as_mut_ptr().wrapping_add(1),
                byte_len,
            );
        }
        let wide_ptr = wide_buf.as_ptr().wrapping_add(1).cast::<SQLWCHAR>();
        // SAFETY: `wide_ptr` is an offset-1 UTF-16LE buffer with a NUL unit.
        let value = unsafe { read_wide_string(wide_ptr, SQL_NTS as SQLINTEGER) }.expect("read");
        assert_eq!(value, "DSN=mock");

        let empty_ptr = wide_buf.as_ptr().wrapping_add(1).cast::<SQLWCHAR>();
        // SAFETY: a zero-length wide read must not require alignment of the
        // (possibly unaligned) pointer.
        let empty = unsafe { read_wide_units(empty_ptr, 0) }.expect("empty");
        assert!(empty.is_empty());
    }
}
