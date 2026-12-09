//! Cancellation entrypoints.
//!
//! `SQLCancel` and `SQLCancelHandle` are out-of-band control calls: they read
//! the sidecar's in-flight record without taking the data round-trip slot and,
//! when the sidecar advertised support, write a `CancelRequest` and wait for its
//! acknowledgement (ADR 0002 decision 4). The host-side policy lives here as a
//! thin adapter; the in-flight record and frame exchange are in
//! `crate::sidecar`.

use crate::odbc::diag::DiagSink;
use crate::odbc::handles;
use crate::odbc::*;
use crate::sidecar::{CancelOutcome, CancelTarget};

use super::common::guard_with_handle;

/// `SQLCancel`: cancel the statement's in-flight operation.
///
/// Delegates to the statement form of `SQLCancelHandle`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLCancel(statement_handle: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the handle is an opaque token; `SQLCancelHandle` validates it and
    // never dereferences it.
    unsafe { SQLCancelHandle(SQL_HANDLE_STMT, statement_handle) }
}

/// `SQLCancelHandle`: cancel an operation in flight on a connection or
/// statement handle.
///
/// An idle handle, or one with no matching operation in flight, is
/// `SQL_SUCCESS` and writes no frame. A valid environment or explicit
/// descriptor handle is `SQL_ERROR`/`HY092`; a freed, null, or unknown token,
/// or a handle that does not match `HandleType`, is `SQL_INVALID_HANDLE`. An
/// operation in flight when the sidecar did not advertise `supports_cancel` is
/// `SQL_ERROR`/`HYC00`, also without a frame. A cancel with support writes a
/// `CancelRequest` for the matching in-flight operation and maps a transport
/// failure or missed acknowledgement to `SQL_ERROR`/`08001`; the transport
/// abandons the in-flight calls, so the requests are lost but the session stays
/// usable. A cancelled original call reports `SQL_ERROR`/`HY008`.
/// `SQLCancelHandle(SQL_HANDLE_STMT, ...)` and `SQLCancel` share the statement
/// path.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLCancelHandle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    guard_with_handle(handle_type, handle, || match handle_type {
        SQL_HANDLE_DBC => {
            let Some(id) = handles::from_handle(handle) else {
                return SQL_INVALID_HANDLE;
            };
            let Some(dbc) = handles::get_dbc(id) else {
                return SQL_INVALID_HANDLE;
            };
            dbc.diags.clear();
            let Some(env) = handles::get_env(dbc.env) else {
                dbc.diags
                    .set("08001", 0, "The environment is not available");
                return SQL_ERROR;
            };
            finish(
                &env,
                CancelTarget::Connection(dbc.connection_id),
                &dbc.diags,
            )
        }
        SQL_HANDLE_STMT => {
            let Some(id) = handles::from_handle(handle) else {
                return SQL_INVALID_HANDLE;
            };
            let Some(stmt) = handles::get_stmt(id) else {
                return SQL_INVALID_HANDLE;
            };
            let Some(dbc) = handles::get_dbc(stmt.connection) else {
                return SQL_INVALID_HANDLE;
            };
            stmt.diags.clear();
            let Some(env) = handles::get_env(dbc.env) else {
                stmt.diags
                    .set("08001", 0, "The environment is not available");
                return SQL_ERROR;
            };
            finish(
                &env,
                CancelTarget::Statement {
                    connection_id: dbc.connection_id,
                    statement_id: id as u64,
                },
                &stmt.diags,
            )
        }
        // The reference reports `HY092` for a valid handle whose type
        // cancellation does not accept; a freed or unknown token is invalid.
        SQL_HANDLE_ENV => {
            let Some(id) = handles::from_handle(handle) else {
                return SQL_INVALID_HANDLE;
            };
            let Some(env) = handles::get_env(id) else {
                return SQL_INVALID_HANDLE;
            };
            env.diags.clear();
            env.diags
                .set("HY092", 0, "Invalid handle type for cancellation");
            SQL_ERROR
        }
        SQL_HANDLE_DESC => {
            let Some(id) = handles::from_handle(handle) else {
                return SQL_INVALID_HANDLE;
            };
            let Some(desc) = handles::get_desc(id) else {
                return SQL_INVALID_HANDLE;
            };
            desc.diags.clear();
            desc.diags
                .set("HY092", 0, "Invalid handle type for cancellation");
            SQL_ERROR
        }
        _ => SQL_INVALID_HANDLE,
    })
}

/// Map a cancel outcome onto the caller's return code and diagnostics.
fn finish(env: &handles::Environment, target: CancelTarget, diags: &DiagSink) -> SQLRETURN {
    match env.cancel(target) {
        CancelOutcome::NoOperation | CancelOutcome::Accepted => SQL_SUCCESS,
        CancelOutcome::Unsupported => {
            diags.set("HYC00", 0, "The sidecar does not support cancellation");
            SQL_ERROR
        }
        CancelOutcome::Rejected { sql_state, message } => {
            diags.set(
                if sql_state.is_empty() {
                    "HY000"
                } else {
                    sql_state.as_str()
                },
                0,
                message,
            );
            SQL_ERROR
        }
        CancelOutcome::Transport => {
            // The gRPC transport abandons the in-flight calls, so the requests
            // are lost but the session stays usable; a truly closed channel is
            // already marked dead.
            diags.set(
                "08001",
                0,
                "The sidecar did not acknowledge the cancellation",
            );
            SQL_ERROR
        }
    }
}
