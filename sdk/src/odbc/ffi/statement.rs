//! Statement entrypoints.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{ExecDirectRequest, request, response};

use crate::odbc::handles;
use crate::odbc::*;

use super::common::{guard_with_handle, handle_operation};
use super::strings::read_string;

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
