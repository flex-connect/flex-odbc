//! Panic firewalls, attribute reply mapping, and request helpers shared by the
//! entrypoints.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{AttributeResponse, request, response};

use crate::odbc::attributes::{AttributeValue, value_width};
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::error::OdbcError;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;

use super::catalog::OdbcText;

/// Panic firewall for the FFI boundary.
pub(super) fn guard(body: impl FnOnce() -> SQLRETURN) -> SQLRETURN {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => SQL_ERROR,
    }
}

/// Panic firewall for a non-ODBC export that returns its own value.
#[cfg(feature = "test-trust-roots")]
pub(super) fn guard_value<T>(fallback: T, body: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(value) => value,
        Err(_) => fallback,
    }
}

/// Panic firewall for a non-ODBC export that returns nothing.
#[cfg(feature = "test-trust-roots")]
pub(super) fn guard_unit(body: impl FnOnce()) {
    drop(catch_unwind(AssertUnwindSafe(body)));
}

/// Panic firewall that also records a diagnostic on the handle the caller used.
///
/// Without this, a panic would return `SQL_ERROR` while a following
/// `SQLGetDiagRec` reported `SQL_NO_DATA`.
pub(super) fn guard_with_handle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
) -> SQLRETURN {
    let gate = {
        let object = handles::from_handle(handle).and_then(handles::get);
        crate::odbc::async_exec::gate_and_poll(handle_type, object.as_ref())
    };
    if let Some(return_code) = gate {
        return return_code;
    }
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => {
            if let Some(id) = handles::from_handle(handle)
                && let Some(object) = handles::get(id)
            {
                let diags = match (handle_type, &object) {
                    (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(env.diags()),
                    (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(dbc.diags()),
                    (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(stmt.diags()),
                    (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => Some(desc.diags()),
                    _ => None,
                };
                if let Some(diags) = diags {
                    diags.set(
                        SqlState::GeneralError,
                        0,
                        "Internal error: a panic was caught at the ODBC boundary",
                    );
                }
            }
            SQL_ERROR
        }
    }
}

/// A handle-resolution failure carrying the ODBC return code.
pub(super) struct ResolveFailure(pub(super) SQLRETURN);

impl From<SQLRETURN> for ResolveFailure {
    fn from(code: SQLRETURN) -> Self {
        Self(code)
    }
}

/// A resolved statement handle and its live connection.
///
/// Resolving the handle, the statement, the connection, and the connected
/// state in one place replaces the repeated FFI preamble ladder. A stale or
/// bogus token, a missing connection, or a disconnected connection is
/// `SQL_INVALID_HANDLE`.
pub(super) struct StmtCtx {
    pub(super) stmt_id: handles::StmtId,
    pub(super) stmt: Arc<handles::Statement>,
    pub(super) dbc: Arc<handles::Connection>,
}

impl StmtCtx {
    pub(super) fn resolve(statement_handle: SQLHSTMT) -> Result<Self, SQLRETURN> {
        let stmt_id = handles::StmtId::from(
            handles::from_handle(statement_handle).ok_or(SQL_INVALID_HANDLE)?,
        );
        let stmt = handles::get_stmt(stmt_id).ok_or(SQL_INVALID_HANDLE)?;
        let dbc = Arc::clone(stmt.connection());
        Ok(Self { stmt_id, stmt, dbc })
    }

    pub(super) fn resolve_connected(statement_handle: SQLHSTMT) -> Result<Self, SQLRETURN> {
        let ctx = Self::resolve(statement_handle)?;
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !ctx.dbc.is_connected() {
            return Err(SQL_INVALID_HANDLE);
        }
        Ok(ctx)
    }
}

/// A resolved connection handle.
///
/// Connection entrypoints that work before connect (and after disconnect)
/// resolve only the handle and the connection object; each entrypoint applies
/// its own connected-state rule.
pub(super) struct DbcCtx {
    pub(super) dbc_id: usize,
    pub(super) dbc: Arc<handles::Connection>,
}

impl DbcCtx {
    pub(super) fn resolve(connection_handle: SQLHDBC) -> Result<Self, SQLRETURN> {
        let dbc_id = handles::from_handle(connection_handle).ok_or(SQL_INVALID_HANDLE)?;
        let dbc = handles::get_dbc(handles::DbcId::from(dbc_id)).ok_or(SQL_INVALID_HANDLE)?;
        Ok(Self { dbc_id, dbc })
    }
}

/// A resolved environment handle.
pub(super) struct EnvCtx {
    pub(super) env_id: handles::EnvId,
    pub(super) env: Arc<handles::Environment>,
}

impl EnvCtx {
    pub(super) fn resolve(environment_handle: SQLHENV) -> Result<Self, SQLRETURN> {
        let raw = handles::from_handle(environment_handle).ok_or(SQL_INVALID_HANDLE)?;
        let env_id = handles::EnvId::from(raw);
        let env = handles::env_object(env_id).ok_or(SQL_INVALID_HANDLE)?;
        Ok(Self { env_id, env })
    }
}

/// A resolved explicit descriptor handle.
pub(super) struct DescCtx {
    pub(super) desc_id: usize,
    pub(super) desc: Arc<crate::odbc::handles::Descriptor>,
}

impl DescCtx {
    pub(super) fn resolve(descriptor_handle: SQLHDESC) -> Result<Self, SQLRETURN> {
        let desc_id = handles::from_handle(descriptor_handle).ok_or(SQL_INVALID_HANDLE)?;
        let desc = handles::get_desc(handles::DescId::from(desc_id)).ok_or(SQL_INVALID_HANDLE)?;
        Ok(Self { desc_id, desc })
    }
}

/// Post a connection-local error through [`finish`] when the environment is live.
pub(super) fn finish_connection_error(dbc: &handles::Connection, error: OdbcError) -> SQLRETURN {
    finish_dbc(dbc.diags(), dbc.env(), dbc, Err(error))
}

/// The environment that owns `dbc`, reached through its explicit parent.
pub(super) fn resolve_env(
    dbc: &handles::Connection,
) -> Result<Arc<handles::Environment>, SQLRETURN> {
    Ok(Arc::clone(dbc.env()))
}

/// Write an attribute value into the application's buffer.
///
/// Integer attributes use the width [`value_width`] names. A character
/// attribute is copied in the active code page, and `StringLengthPtr` receives
/// the untruncated byte count. The wide form writes UTF-16LE with a
/// byte-counted `BufferLength`: it must be non-negative and even, and
/// `StringLengthPtr` receives the untruncated byte count.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the width the attribute's
/// documented type selects (`BufferLength` bytes for a character attribute),
/// and `string_length_pointer` must be null or writable.
pub(super) unsafe fn write_attribute_output<E: OdbcText>(
    diags: &DiagSink,
    attribute: SQLINTEGER,
    value: AttributeValue,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    match value {
        AttributeValue::Integer(value) => {
            if !value_pointer.is_null() {
                // SAFETY: the caller supplies a buffer of the documented
                // width; unaligned writes tolerate buffers that are not
                // naturally aligned.
                unsafe {
                    match value_width(attribute) {
                        width if width == std::mem::size_of::<SQLULEN>() => {
                            value_pointer
                                .cast::<SQLULEN>()
                                .write_unaligned(value as SQLULEN);
                        }
                        width if width == std::mem::size_of::<SQLPOINTER>() => {
                            value_pointer
                                .cast::<SQLPOINTER>()
                                .write_unaligned(value as SQLPOINTER);
                        }
                        _ => {
                            value_pointer
                                .cast::<SQLUINTEGER>()
                                .write_unaligned(value as SQLUINTEGER);
                        }
                    }
                }
            }
            SQL_SUCCESS
        }
        AttributeValue::Text(text) => {
            let mut length: SQLSMALLINT = 0;
            // SAFETY: the caller guarantees `value_pointer` is writable for
            // `buffer_length` bytes (or null) and `length` is writable.
            let return_code = unsafe {
                E::write(
                    value_pointer.cast::<E::Unit>(),
                    buffer_length,
                    &text,
                    &mut length,
                )
            };
            if return_code == SQL_ERROR {
                diags.invalid_length();
                return SQL_ERROR;
            }
            if !string_length_pointer.is_null() {
                // SAFETY: checked non-null above.
                unsafe { string_length_pointer.write_unaligned(SQLINTEGER::from(length)) };
            }
            if return_code == SQL_SUCCESS_WITH_INFO {
                diags.truncated();
            }
            return_code
        }
    }
}

/// Send one forwarded attribute request under `deadline` and return the reply
/// (ADR 0012 decisions 5 and 6).
///
/// The body is built after the channel is acquired, from the connection's
/// current sidecar id, so an idle reopen that re-allocates the server-side
/// connection cannot leave the frame with a stale id.
///
/// No registry or object lock is held across the round trip; the caller owns
/// the diagnostics, environment, and connection handles.
pub(super) fn request_attribute(
    env: &handles::Environment,
    dbc: &handles::Connection,
    build: impl FnOnce(u64) -> request::Body,
    deadline: Option<Duration>,
) -> Result<AttributeResponse, crate::odbc::error::OdbcError> {
    match env.request_with_connection(dbc, build, deadline) {
        Ok(response::Body::Attribute(reply)) => Ok(reply),
        Ok(_) => Err(crate::odbc::error::OdbcError::new(
            SqlState::GeneralError,
            0,
            crate::odbc::diag::unexpected_reply_message("an attribute request"),
        )),
        Err(error) => Err(request_failure(
            error,
            SqlState::ConnectionTimeoutExpired,
            SqlState::CommunicationLinkFailure,
            "",
        )),
    }
}

/// Map an attribute error onto `SQL_ERROR` and its diagnostic.
pub(super) fn set_attribute_error(
    diags: &DiagSink,
    error: &crate::odbc::attributes::AttributeError,
) -> SQLRETURN {
    diags.set(error.sql_state(), 0, error.message());
    SQL_ERROR
}

pub(super) use crate::odbc::handles::{finish, finish_dbc};
pub(super) use crate::odbc::response::{
    handle_operation, map_reply, operation_status, operation_succeeded, request_failure,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_converts_panics_to_sql_error() {
        assert_eq!(guard(|| panic!("boom")), SQL_ERROR);
        assert_eq!(guard(|| SQL_SUCCESS), SQL_SUCCESS);
    }

    #[test]
    fn panic_leaves_a_diagnostic_on_the_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());

        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        let records = handles::get_env(env).expect("env").diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn disconnected_connection_with_live_statement_is_invalid_handle() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc object");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        // Clear the connected flag without freeing the statement, as a
        // disconnect would if the statement stayed registered.
        assert!(dbc_object.take_connected());
        drop(dbc_object);
        let stmt_handle = handles::to_handle(stmt.get());

        assert_eq!(
            StmtCtx::resolve_connected(stmt_handle).err(),
            Some(SQL_INVALID_HANDLE)
        );

        // `SQLNumResultCols` resolves through `StmtCtx::resolve_connected`.
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement token is live and `count` is writable.
        let return_code = unsafe { crate::odbc::ffi::SQLNumResultCols(stmt_handle, &mut count) };
        assert_eq!(return_code, SQL_INVALID_HANDLE);

        // `SQLTables` resolves through `with_stmt`.
        // SAFETY: the statement token is live; null filters are unconstrained.
        let return_code = unsafe {
            crate::odbc::ffi::SQLTables(
                stmt_handle,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(return_code, SQL_INVALID_HANDLE);

        assert_eq!(handles::free(SQL_HANDLE_STMT, stmt_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }
}
