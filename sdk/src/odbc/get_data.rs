//! The `SQLGetData` state machine.
//!
//! A read is keyed by `(column, target type)`: changing either restarts it.
//! Fixed-size C targets are consumed after one successful conversion, while
//! character targets continue from a byte offset in the encoded target. A NULL
//! cell reports `SQL_NULL_DATA` without consuming the column (that deviation
//! stays open in `docs/deferred.md`). Fetch, execute, and page replacement
//! clear the read state.

use flex_odbc_proto::Column;

use crate::odbc::convert::types::{c_type_size, is_deferred_c_type, is_known_c_type};
use crate::odbc::convert::{SQL_STATE_STRING_TRUNCATION, SqlValue, convert, value_from_cell};
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::{Cursor, ReadState};
use crate::odbc::*;
use crate::platform::encode_ansi;

/// Read one unbound column of the current row. The caller has validated the
/// statement and connection handles; this function owns the cursor-state and
/// buffer checks.
///
/// # Safety
///
/// `target_value` must be writable for the bytes the chosen C target writes
/// (the C type's size for fixed targets, `buffer_length` for character
/// targets), and `length_or_indicator` must be null or writable.
pub(crate) unsafe fn get_data(
    cursor: &mut Cursor,
    diags: &DiagSink,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    let Some(row) = cursor.current_row() else {
        diags.set(
            "24000",
            0,
            "Invalid cursor state: SQLFetch has not positioned the cursor on a row",
        );
        return SQL_ERROR;
    };

    let column = usize::from(column_number);
    if column == 0 || column > cursor.result.columns.len() {
        diags.set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }

    if !is_known_c_type(target_type) {
        diags.set(
            "HY003",
            0,
            format!("Invalid application buffer type: C type {target_type}"),
        );
        return SQL_ERROR;
    }
    if is_deferred_c_type(target_type) {
        diags.set(
            "HYC00",
            0,
            format!("Optional feature not implemented: C type {target_type} is not supported"),
        );
        return SQL_ERROR;
    }
    if buffer_length < 0 {
        diags.set("HY090", 0, "Invalid string or buffer length");
        return SQL_ERROR;
    }

    let fixed_size = c_type_size(target_type);
    if fixed_size.is_some() {
        // A fixed target writes the C type's size regardless of BufferLength,
        // so a NULL pointer is never safe.
        if target_value.is_null() {
            diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }
    } else if target_value.is_null() && buffer_length > 0 {
        diags.set("HY009", 0, "Invalid use of null pointer");
        return SQL_ERROR;
    }

    // The column bounds check above guarantees this metadata entry exists.
    let column_metadata: &Column = &cursor.result.columns[column - 1];
    let Some(cell) = row.cells.get(column - 1) else {
        diags.set("HY000", 0, "The sidecar returned a row with too few cells");
        return SQL_ERROR;
    };

    let value = match value_from_cell(column_metadata, cell) {
        Ok(value) => value,
        Err(error) => {
            diags.set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    };

    if value == SqlValue::Null {
        if !length_or_indicator.is_null() {
            // SAFETY: the caller supplies a writable SQLLEN when the pointer is
            // non-null.
            unsafe { *length_or_indicator = SQL_NULL_DATA };
        }
        return SQL_SUCCESS;
    }

    let conversion = match convert(&value, column_metadata, target_type, buffer_length) {
        Ok(conversion) => conversion,
        Err(error) => {
            diags.set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    };

    let fresh = !cursor
        .read_state
        .as_ref()
        .is_some_and(|state| state.column == column - 1 && state.target_type == target_type);
    if fresh {
        cursor.read_state = Some(ReadState {
            column: column - 1,
            target_type,
            offset: 0,
            consumed: false,
        });
    } else if cursor
        .read_state
        .as_ref()
        .is_some_and(|state| state.consumed)
    {
        return SQL_NO_DATA;
    }

    match conversion.data {
        super::convert::TargetData::Fixed(bytes) => {
            // SAFETY: the caller guarantees the fixed target is writable for
            // the C type's size, and the pointer was checked non-null.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), target_value as *mut u8, bytes.len());
            }
            if !length_or_indicator.is_null() {
                // SAFETY: as above.
                unsafe { *length_or_indicator = bytes.len() as SQLLEN };
            }
            if let Some(state) = cursor.read_state.as_mut() {
                state.consumed = true;
            }
            if let Some(warning) = conversion.warning {
                diags.push(warning, 0, "Fractional truncation");
                return SQL_SUCCESS_WITH_INFO;
            }
            SQL_SUCCESS
        }
        super::convert::TargetData::Char(text) => {
            // SAFETY: the caller guarantees the character target is writable
            // for `buffer_length` bytes.
            unsafe {
                write_character(
                    cursor,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    encode_ansi(&text),
                    1,
                    conversion.warning,
                    fresh,
                )
            }
        }
        super::convert::TargetData::Wchar(text) => {
            let mut bytes = Vec::with_capacity(text.len() * 2);
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            // SAFETY: as above, with UTF-16LE units.
            unsafe {
                write_character(
                    cursor,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    bytes,
                    2,
                    conversion.warning,
                    fresh,
                )
            }
        }
    }
}

/// Copy the next part of an encoded character target and report its
/// indicator, truncation warning, and consumption.
#[allow(clippy::too_many_arguments)]
unsafe fn write_character(
    cursor: &mut Cursor,
    diags: &DiagSink,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
    encoded: Vec<u8>,
    unit: usize,
    warning: Option<&'static str>,
    fresh: bool,
) -> SQLRETURN {
    let Some(state) = cursor.read_state.as_mut() else {
        // The caller always installs the state before dispatching here.
        diags.set("HY000", 0, "Internal error: no SQLGetData read state");
        return SQL_ERROR;
    };
    if state.offset > encoded.len() {
        // A malformed stream or a changed target cannot walk past the value.
        state.offset = encoded.len();
    }
    if !fresh && state.offset >= encoded.len() {
        state.consumed = true;
        return SQL_NO_DATA;
    }

    let offset = state.offset;
    let remaining = encoded.len() - offset;
    let capacity_units = if buffer_length >= unit as SQLLEN {
        (buffer_length as usize / unit) - 1
    } else {
        0
    };
    let capacity_bytes = capacity_units * unit;
    let copied = capacity_bytes.min(remaining);

    if copied > 0 {
        // SAFETY: the caller guarantees the target buffer is writable for
        // `buffer_length` bytes, and `copied <= buffer_length`.
        unsafe {
            std::ptr::copy_nonoverlapping(
                encoded.as_ptr().add(offset),
                target_value as *mut u8,
                copied,
            );
        }
    }
    if buffer_length >= unit as SQLLEN {
        // SAFETY: `copied <= capacity_bytes <= buffer_length - unit`, so the
        // terminator fits.
        unsafe {
            std::ptr::write_bytes((target_value as *mut u8).add(copied), 0, unit);
        }
    }
    state.offset += copied;
    if copied == remaining {
        state.consumed = true;
    }

    if !length_or_indicator.is_null() {
        // SAFETY: as above.
        unsafe { *length_or_indicator = remaining as SQLLEN };
    }

    // Warning precedence: fractional truncation (a conversion warning) is more
    // specific than right truncation.
    if let Some(warning) = warning {
        diags.push(warning, 0, "Fractional truncation");
        return SQL_SUCCESS_WITH_INFO;
    }
    if remaining > capacity_bytes || buffer_length < unit as SQLLEN {
        diags.push(
            SQL_STATE_STRING_TRUNCATION,
            0,
            "String data, right truncated",
        );
        return SQL_SUCCESS_WITH_INFO;
    }
    SQL_SUCCESS
}
