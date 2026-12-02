//! Statement entrypoints: execute, fetch, get-data, and free.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{ExecDirectRequest, FetchRequest, FreeStmtRequest, request, response};

use crate::odbc::convert::{SqlValue, render_sql_c_char, value_from_cell};
use crate::odbc::handles::{self, CursorStep};
use crate::odbc::*;
use crate::platform::encode_ansi;

use super::common::{guard_with_handle, handle_operation};
use super::strings::read_string;

/// Best-effort `free_stmt` notification for a statement that is being dropped.
///
/// The reply and any IPC error are ignored; the local handle free decides the
/// return code.
pub(super) fn notify_free_stmt(statement_id: usize) {
    let Some(stmt) = handles::get_stmt(statement_id) else {
        return;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection) else {
        return;
    };
    let Some(env) = handles::get_env(dbc.env) else {
        return;
    };
    let _ = env.request(request::Body::FreeStmt(FreeStmtRequest {
        connection_id: dbc.connection_id,
        statement_id: statement_id as u64,
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLExecDirect(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER,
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

        if statement_text.is_null() {
            stmt.diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
            stmt.diags
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `text_length` bytes, or NUL-terminated for SQL_NTS.
        let query = match unsafe { read_string(statement_text, text_length) } {
            Ok(query) => query,
            Err(error) => {
                stmt.diags.set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };

        let Some(env) = handles::get_env(dbc.env) else {
            stmt.diags
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        *handles::lock(&stmt.cursor) = None;

        let request = request::Body::ExecDirect(ExecDirectRequest {
            connection_id: dbc.connection_id,
            statement_id: stmt_id as u64,
            query,
            // The host drives bulk reads with a bounded page size.
            max_rows: PAGE_SIZE,
        });
        match env.request(request) {
            Ok(response::Body::Operation(operation)) if operation.success => {
                let result = operation.result.unwrap_or_default();
                let cursor = operation
                    .page
                    .map(|page| handles::Cursor::new(result, page));
                *handles::lock(&stmt.cursor) = cursor;
                SQL_SUCCESS
            }
            Ok(response::Body::Operation(operation)) => handle_operation(&stmt.diags, operation),
            Ok(_) => {
                stmt.diags.set(
                    "08001",
                    0,
                    "The sidecar returned an unexpected response to exec_direct",
                );
                SQL_ERROR
            }
            Err(error) => {
                stmt.diags
                    .set("08S01", 0, format!("Sidecar communication failed: {error}"));
                env.shutdown();
                SQL_ERROR
            }
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFetch(statement_handle: SQLHSTMT) -> SQLRETURN {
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

        let step = {
            let mut cursor = handles::lock(&stmt.cursor);
            match cursor.as_mut() {
                None => {
                    stmt.diags.set(
                        "HY010",
                        0,
                        "Function sequence error: the statement has no open cursor",
                    );
                    return SQL_ERROR;
                }
                Some(cursor) => cursor.advance(),
            }
        };
        match step {
            CursorStep::Row => return SQL_SUCCESS,
            CursorStep::NoData => return SQL_NO_DATA,
            // The batch is consumed and the sidecar holds more rows; ask for
            // the next batch below.
            CursorStep::More => {}
        }

        let Some(env) = handles::get_env(dbc.env) else {
            stmt.diags
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        let request = request::Body::Fetch(FetchRequest {
            connection_id: dbc.connection_id,
            statement_id: stmt_id as u64,
            // The host drives bulk reads with a bounded page size.
            max_rows: PAGE_SIZE,
        });
        let page = match env.request(request) {
            Ok(response::Body::Operation(operation)) if operation.success => match operation.page {
                Some(page) => page,
                None => {
                    stmt.diags
                        .set("08001", 0, "The sidecar returned no page for fetch");
                    return SQL_ERROR;
                }
            },
            Ok(response::Body::Operation(operation)) => {
                return handle_operation(&stmt.diags, operation);
            }
            Ok(_) => {
                stmt.diags.set(
                    "08001",
                    0,
                    "The sidecar returned an unexpected response to fetch",
                );
                return SQL_ERROR;
            }
            Err(error) => {
                stmt.diags
                    .set("08S01", 0, format!("Sidecar communication failed: {error}"));
                env.shutdown();
                return SQL_ERROR;
            }
        };

        let mut cursor = handles::lock(&stmt.cursor);
        match cursor.as_mut() {
            Some(cursor) => match cursor.replace_page(page) {
                CursorStep::Row => SQL_SUCCESS,
                // An empty page, or one that cannot carry another row.
                CursorStep::More | CursorStep::NoData => SQL_NO_DATA,
            },
            // The cursor disappears if a concurrent execute or free raced this
            // fetch; direct-FFI callers must not race a statement operation.
            None => {
                stmt.diags.set(
                    "HY010",
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                SQL_ERROR
            }
        }
    })
}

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

        let Some(column_metadata) = cursor.result.columns.get(column - 1) else {
            stmt.diags.set(
                "HY000",
                0,
                "The sidecar returned a row without column metadata",
            );
            return SQL_ERROR;
        };
        let Some(cell) = row.cells.get(column - 1) else {
            stmt.diags
                .set("HY000", 0, "The sidecar returned a row with too few cells");
            return SQL_ERROR;
        };

        // The wire carries a typed value; validate it against the column's SQL
        // type and render the interim SQL_C_CHAR text.
        let value = match value_from_cell(column_metadata, cell) {
            Ok(value) => value,
            Err(error) => {
                stmt.diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };

        if value == SqlValue::Null {
            if !length_or_indicator.is_null() {
                // SAFETY: the caller supplies a writable SQLLEN when the
                // pointer is non-null.
                unsafe { *length_or_indicator = SQL_NULL_DATA };
            }
            return SQL_SUCCESS;
        }

        let text = match render_sql_c_char(&value) {
            Ok(text) => text,
            Err(error) => {
                stmt.diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };
        // The ANSI entrypoint returns the active-code-page conversion.
        let ansi = encode_ansi(&text);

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

/// Close the cursor opened on the statement and discard pending results.
///
/// This is host-local and sends nothing to the sidecar. Closing when no cursor
/// is open is `SQL_ERROR`/`24000`, which distinguishes it from
/// `SQLFreeStmt(SQL_CLOSE)` (that option succeeds with no cursor).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLCloseCursor(statement_handle: SQLHSTMT) -> SQLRETURN {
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

        if handles::lock(&stmt.cursor).take().is_none() {
            stmt.diags.set(
                "24000",
                0,
                "Invalid cursor state: the statement has no open cursor",
            );
            return SQL_ERROR;
        }
        SQL_SUCCESS
    })
}

/// Close the cursor, release bindings or parameters, or drop the statement
/// handle.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeStmt(
    statement_handle: SQLHSTMT,
    option: SQLUSMALLINT,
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

        match option {
            SQL_CLOSE => {
                // Closing discards pending results; a later SQLFetch finds no
                // open cursor (`HY010`).
                *handles::lock(&stmt.cursor) = None;
                SQL_SUCCESS
            }
            // No column buffers are bound yet, so there is nothing to release.
            SQL_UNBIND => SQL_SUCCESS,
            // No parameter buffers are bound yet, so there is nothing to
            // release.
            SQL_RESET_PARAMS => SQL_SUCCESS,
            SQL_DROP => {
                // Release the sidecar statement and invalidate the token.
                notify_free_stmt(stmt_id);
                handles::free(SQL_HANDLE_STMT, statement_handle)
            }
            _ => {
                stmt.diags.set("HY092", 0, "Option type out of range");
                SQL_ERROR
            }
        }
    })
}
