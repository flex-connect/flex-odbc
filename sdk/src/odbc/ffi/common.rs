//! Panic firewalls and response handling shared by the entrypoints.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use flex_odbc_proto::{AttributeResponse, OperationResponse, OperationStatus, request, response};

use crate::error::IpcError;
use crate::odbc::attributes::{AttributeValue, value_width};
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;

use super::strings::{write_output_string, write_wide_output_string_bytes};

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
    let _ = catch_unwind(AssertUnwindSafe(body));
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
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => {
            if let Some(id) = handles::from_handle(handle) {
                if let Some(object) = handles::get(id) {
                    let diags = match (handle_type, &object) {
                        (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(&env.diags),
                        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(&dbc.diags),
                        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(&stmt.diags),
                        (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => Some(&desc.diags),
                        _ => None,
                    };
                    if let Some(diags) = diags {
                        diags.set(
                            "HY000",
                            0,
                            "Internal error: a panic was caught at the ODBC boundary",
                        );
                    }
                }
            }
            SQL_ERROR
        }
    }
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
pub(super) unsafe fn write_attribute_output(
    diags: &DiagSink,
    attribute: SQLINTEGER,
    value: AttributeValue,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
    wide: bool,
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
            if wide {
                // A UTF-16LE buffer holds whole units, so the reference
                // requires an even byte length. Validate it before the
                // null-output check, as the ANSI branch does.
                if buffer_length < 0 || buffer_length % 2 != 0 {
                    diags.set("HY090", 0, "Invalid string or buffer length");
                    return SQL_ERROR;
                }
                // Clamp to an even `SQLSMALLINT`, leaving a whole unit for the
                // NUL terminator.
                let buffer_length =
                    buffer_length.min(SQLSMALLINT::MAX as SQLINTEGER - 1) as SQLSMALLINT;
                let mut length: SQLSMALLINT = 0;
                // SAFETY: forwarded from the caller.
                let return_code = unsafe {
                    write_wide_output_string_bytes(
                        value_pointer.cast(),
                        buffer_length,
                        &text,
                        &mut length,
                    )
                };
                if !string_length_pointer.is_null() {
                    // SAFETY: checked non-null above.
                    unsafe { *string_length_pointer = SQLINTEGER::from(length) };
                }
                if return_code == SQL_SUCCESS_WITH_INFO {
                    diags.push("01004", 0, "String data, right truncated");
                }
                return return_code;
            }
            if buffer_length < 0 {
                diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            let buffer_length = buffer_length.min(SQLSMALLINT::MAX as SQLINTEGER) as SQLSMALLINT;
            let mut length: SQLSMALLINT = 0;
            // SAFETY: forwarded from the caller.
            let return_code = unsafe {
                write_output_string(value_pointer.cast(), buffer_length, &text, &mut length)
            };
            if !string_length_pointer.is_null() {
                // SAFETY: checked non-null above.
                unsafe { *string_length_pointer = SQLINTEGER::from(length) };
            }
            if return_code == SQL_SUCCESS_WITH_INFO {
                diags.push("01004", 0, "String data, right truncated");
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
    diags: &DiagSink,
    env: &handles::Environment,
    dbc: &handles::Connection,
    build: impl FnOnce(u64) -> request::Body,
    deadline: Option<Duration>,
) -> Result<AttributeResponse, SQLRETURN> {
    match env.request_with_connection(dbc, build, deadline) {
        Ok(response::Body::Attribute(reply)) => Ok(reply),
        Ok(_) => {
            diags.set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to an attribute request",
            );
            Err(SQL_ERROR)
        }
        Err(error) => Err(handle_request_failure(
            diags,
            env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        )),
    }
}

/// Map an attribute error onto `SQL_ERROR` and its diagnostic.
pub(super) fn set_attribute_error(
    diags: &DiagSink,
    error: crate::odbc::attributes::AttributeError,
) -> SQLRETURN {
    diags.set(error.sql_state(), 0, error.message());
    SQL_ERROR
}

/// The reply's explicit status, or `UNSPECIFIED` when a protocol-v1 sidecar
/// omitted it (or sent a value this host does not know).
pub(super) fn operation_status(operation: &OperationResponse) -> OperationStatus {
    OperationStatus::try_from(operation.status).unwrap_or(OperationStatus::Unspecified)
}

/// Whether the reply is a successful outcome whose payload the caller should
/// install. An `UNSPECIFIED` status falls back to `success`.
pub(super) fn operation_succeeded(operation: &OperationResponse) -> bool {
    match operation_status(operation) {
        OperationStatus::Success | OperationStatus::SuccessWithInfo => true,
        OperationStatus::NoData | OperationStatus::Error => false,
        OperationStatus::Unspecified => operation.success,
    }
}

/// Map a failed request onto `SQL_ERROR` and its diagnostic.
///
/// A missed deadline is not a transport failure: it posts `timeout_state`
/// (`HYT00` for a query or login deadline, `HYT01` for a connection deadline).
/// A server-reported per-request failure posts `HY000`: the channel is intact
/// and the peer rejected this one request. Any other failure posts
/// `transport_state` (`08S01` after establishment, `08001` while establishing)
/// and shuts the sidecar down unless the transport already applied the error's
/// fate.
pub(super) fn handle_request_failure(
    diags: &DiagSink,
    env: &handles::Environment,
    error: &IpcError,
    timeout_state: &'static str,
    transport_state: &'static str,
    context: &str,
) -> SQLRETURN {
    let state = if matches!(error, IpcError::Timeout { .. }) {
        timeout_state
    } else if error.is_server_failure() {
        "HY000"
    } else {
        transport_state
    };
    diags.set(state, 0, format!("{context}: {error}"));
    if !error.transport_applied_fate() {
        env.shutdown();
    }
    SQL_ERROR
}

/// Map a sidecar operation result onto an ODBC return code and diagnostics.
///
/// `SUCCESS` posts no record, `SUCCESS_WITH_INFO` posts the reply's SQLSTATE
/// (default `01000`) and message, `NO_DATA` posts no record, and `ERROR` posts
/// its SQLSTATE (default `HY000`) and message. `UNSPECIFIED` keeps the
/// protocol-v1 behavior derived from `success`.
pub(super) fn handle_operation(diags: &DiagSink, operation: OperationResponse) -> SQLRETURN {
    handle_operation_ref(diags, &operation)
}

/// [`handle_operation`] for a caller that still holds the reply to install its
/// `Result`/`Page` from.
pub(super) fn handle_operation_ref(diags: &DiagSink, operation: &OperationResponse) -> SQLRETURN {
    match operation_status(operation) {
        OperationStatus::Success => SQL_SUCCESS,
        OperationStatus::SuccessWithInfo => {
            let state = if operation.sql_state.is_empty() {
                "01000"
            } else {
                operation.sql_state.as_str()
            };
            diags.push(state, 0, operation.error_message.clone());
            SQL_SUCCESS_WITH_INFO
        }
        OperationStatus::NoData => SQL_NO_DATA,
        OperationStatus::Error => operation_error(diags, operation),
        OperationStatus::Unspecified => {
            if operation.success {
                SQL_SUCCESS
            } else {
                operation_error(diags, operation)
            }
        }
    }
}

/// Post an error reply's diagnostic and return `SQL_ERROR`.
fn operation_error(diags: &DiagSink, operation: &OperationResponse) -> SQLRETURN {
    let state = if operation.sql_state.is_empty() {
        "HY000"
    } else {
        operation.sql_state.as_str()
    };
    let message = if operation.error_message.is_empty() {
        "The sidecar rejected the operation"
    } else {
        operation.error_message.as_str()
    };
    diags.set(state, 0, message);
    SQL_ERROR
}

/// The reply's explicit attribute status, or `UNSPECIFIED` when the sidecar
/// omitted it (or sent a value this host does not know).
pub(super) fn attribute_status(reply: &AttributeResponse) -> OperationStatus {
    OperationStatus::try_from(reply.status).unwrap_or(OperationStatus::Unspecified)
}

/// Map an `AttributeResponse` onto a return code and diagnostics (ADR 0012
/// decision 5).
///
/// `SUCCESS`/`UNSPECIFIED` with `success` is `SQL_SUCCESS`; a
/// `SUCCESS_WITH_INFO` status posts its SQLSTATE (default `01000`) and message;
/// `NO_DATA` is `SQL_NO_DATA`; an error posts its SQLSTATE (default `HY000`)
/// and message. The caller treats a success reply whose value is missing as
/// malformed.
pub(super) fn handle_attribute_reply(diags: &DiagSink, reply: &AttributeResponse) -> SQLRETURN {
    match attribute_status(reply) {
        OperationStatus::Success => SQL_SUCCESS,
        OperationStatus::SuccessWithInfo => {
            let state = if reply.sql_state.is_empty() {
                "01000"
            } else {
                reply.sql_state.as_str()
            };
            diags.push(state, 0, reply.error_message.clone());
            SQL_SUCCESS_WITH_INFO
        }
        OperationStatus::NoData => SQL_NO_DATA,
        OperationStatus::Error => attribute_error(diags, reply),
        OperationStatus::Unspecified => {
            if reply.success {
                SQL_SUCCESS
            } else {
                attribute_error(diags, reply)
            }
        }
    }
}

/// Post an attribute error reply's diagnostic and return `SQL_ERROR`.
fn attribute_error(diags: &DiagSink, reply: &AttributeResponse) -> SQLRETURN {
    let state = if reply.sql_state.is_empty() {
        "HY000"
    } else {
        reply.sql_state.as_str()
    };
    let message = if reply.error_message.is_empty() {
        "The sidecar rejected the attribute"
    } else {
        reply.error_message.as_str()
    };
    diags.set(state, 0, message);
    SQL_ERROR
}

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
        let handle = handles::to_handle(env);

        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        let records = handles::get_env(env).expect("env").diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }
}
