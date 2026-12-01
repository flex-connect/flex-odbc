//! Fetch entrypoint.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{FetchRequest, request, response};

use crate::odbc::handles::{self, CursorStep};
use crate::odbc::*;

use super::common::{guard_with_handle, handle_operation};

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
            // Zero asks the sidecar for its default batch size.
            max_rows: 0,
        });
        let row_set = match env.request(request) {
            Ok(response::Body::Operation(operation)) if operation.success => {
                match operation.row_set {
                    Some(row_set) => row_set,
                    None => {
                        stmt.diags
                            .set("08001", 0, "The sidecar returned no row set for fetch");
                        return SQL_ERROR;
                    }
                }
            }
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
            Some(cursor) => match cursor.replace_batch(row_set) {
                CursorStep::Row => SQL_SUCCESS,
                // An empty reply, or one that cannot carry another row.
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
