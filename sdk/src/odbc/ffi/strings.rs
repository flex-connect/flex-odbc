//! String and buffer helpers at the ANSI/CP_ACP boundary.

use crate::error::DriverError;
use crate::odbc::*;
use crate::platform::{decode_ansi, encode_ansi};

/// Upper bound for any single string taken from the application.
pub(super) const MAX_STRING_BYTES: usize = 1 << 20;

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
    if pointer.is_null() {
        return Ok(Vec::new());
    }

    if length < 0 {
        if length != SQL_NTS as SQLINTEGER {
            return Err(DriverError::InvalidLength(length));
        }
        let mut len = 0usize;
        while len < MAX_STRING_BYTES {
            // SAFETY: the caller guarantees a readable NUL-terminated buffer.
            if unsafe { *pointer.add(len) } == 0 {
                // SAFETY: `len` bytes precede the NUL.
                return Ok(unsafe { std::slice::from_raw_parts(pointer, len) }.to_vec());
            }
            len += 1;
        }
        return Err(DriverError::StringTooLong);
    }

    let len = length as usize;
    if len > MAX_STRING_BYTES {
        return Err(DriverError::StringTooLong);
    }
    // SAFETY: the caller guarantees `length` readable bytes.
    Ok(unsafe { std::slice::from_raw_parts(pointer, len) }.to_vec())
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

/// Quote a connection-string value when ODBC's grammar requires it.
pub(super) fn quote_value(value: &str) -> String {
    let needs_braces = value.contains([';', '{', '}', '=']) || value.trim() != value;
    if !needs_braces {
        return value.to_owned();
    }
    format!("{{{}}}", value.replace('}', "}}"))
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
        // SAFETY: checked non-null above.
        unsafe { *length_pointer = full_length };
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn negative_output_buffer_length_is_an_error() {
        let mut buffer = [0u8; 8];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_output_string(buffer.as_mut_ptr(), -1, "abc", &mut length) },
            SQL_ERROR
        );
    }
}
