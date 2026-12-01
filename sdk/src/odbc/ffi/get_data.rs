//! `SQLGetData` entrypoint.

use std::sync::atomic::Ordering;

use crate::odbc::handles;
use crate::odbc::*;
use crate::platform::encode_ansi;

use super::common::guard_with_handle;

/// Read the value of one unbound column of the current row into a character
/// buffer. `SQLBindCol`, wide entrypoints, and non-character target types are
/// not implemented.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetData(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(stmt_id) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.connected.load(Ordering::Acquire) {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags.clear();

        let mut cursor = handles::lock(&stmt.cursor);
        let Some(cursor) = cursor.as_mut() else {
            stmt.diags.set(
                "HY010",
                0,
                "Function sequence error: the statement has no result set",
            );
            return SQL_ERROR;
        };
        // The cursor must be positioned on a row by SQLFetch; an executed
        // statement whose cursor has not moved is a different state from a
        // statement that was never executed.
        let Some(row) = cursor.current_row() else {
            stmt.diags.set(
                "24000",
                0,
                "Invalid cursor state: SQLFetch has not positioned the cursor on a row",
            );
            return SQL_ERROR;
        };

        let column = usize::from(column_number);
        if column == 0 || column > cursor.result.columns.len() {
            stmt.diags.set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }
        if target_type != SQL_C_CHAR {
            stmt.diags.set(
                "HYC00",
                0,
                "Optional feature not implemented: only SQL_C_CHAR is supported",
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            stmt.diags
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
        if target_value.is_null() && buffer_length > 0 {
            stmt.diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        let Some(cell) = row.cells.get(column - 1) else {
            stmt.diags
                .set("HY000", 0, "The sidecar returned a row with too few cells");
            return SQL_ERROR;
        };

        if cell.null {
            if !length_or_indicator.is_null() {
                // SAFETY: the caller supplies a writable SQLLEN when the
                // pointer is non-null.
                unsafe { *length_or_indicator = SQL_NULL_DATA };
            }
            return SQL_SUCCESS;
        }

        // The protocol carries UTF-8 value bytes; the ANSI entrypoint returns
        // the active-code-page conversion.
        let value = String::from_utf8_lossy(&cell.value);
        let ansi = encode_ansi(&value);

        // A read of the same column continues from the prior offset; a
        // different column starts over.
        if cursor.read_column != Some(column) {
            cursor.read_column = Some(column);
            cursor.read_offset = 0;
        } else if cursor.read_offset >= ansi.len() {
            return SQL_NO_DATA;
        }

        let offset = cursor.read_offset;
        let remaining = ansi.len() - offset;
        let capacity = if buffer_length > 0 {
            (buffer_length as usize) - 1
        } else {
            0
        };
        let copied = capacity.min(remaining);
        if copied > 0 {
            // SAFETY: the caller guarantees the target buffer is writable for
            // `buffer_length` bytes, and `copied <= buffer_length - 1`.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    ansi.as_ptr().add(offset),
                    target_value as *mut u8,
                    copied,
                );
            }
        }
        if buffer_length > 0 {
            // SAFETY: `buffer_length >= 1`, so `copied` is a valid index for
            // the NUL terminator.
            unsafe { *((target_value as *mut u8).add(copied)) = 0 };
        }
        cursor.read_offset = offset + copied;

        // The reference reports the converted length available before this
        // call's truncation, and the remaining length on a continuation.
        if !length_or_indicator.is_null() {
            // SAFETY: as above.
            unsafe { *length_or_indicator = remaining as SQLLEN };
        }
        if remaining > capacity || buffer_length == 0 {
            stmt.diags.push("01004", 0, "String data, right truncated");
            SQL_SUCCESS_WITH_INFO
        } else {
            SQL_SUCCESS
        }
    })
}
