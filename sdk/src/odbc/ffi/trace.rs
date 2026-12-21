//! The driver-owned ODBC call trace wrapper (ADR 0030).
//!
//! Every exported entrypoint calls [`traced_handle`] or [`traced_alloc_env`]
//! around its body. The wrapper sits outside `guard_with_handle`: it resolves
//! the live handle, captures the environment's trace configuration and the
//! diagnostic sink before the call, runs the body, and then formats and writes
//! one line inside its own `catch_unwind`. A trace defect never unwinds into
//! the host and never changes the return code.
//!
//! The formatter closures never dereference application pointers. String
//! arguments are noted by the entrypoint through [`crate::trace::note_text`]
//! or [`crate::trace::note_connection_string`] after it has read and validated
//! them; the formatter only reads those notes and the pointer values.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::SystemTime;

use crate::odbc::diag::DiagSink;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;
use crate::trace::{self, HandleKind, TraceConfig};

/// Map an ODBC handle type to its trace kind.
pub(super) fn handle_kind(handle_type: SQLSMALLINT) -> Option<HandleKind> {
    match handle_type {
        SQL_HANDLE_ENV => Some(HandleKind::Env),
        SQL_HANDLE_DBC => Some(HandleKind::Dbc),
        SQL_HANDLE_STMT => Some(HandleKind::Stmt),
        SQL_HANDLE_DESC => Some(HandleKind::Desc),
        _ => None,
    }
}

/// Whether `object` is the kind `handle_type` names.
fn object_matches(handle_type: SQLSMALLINT, object: &HandleObject) -> bool {
    matches!(
        (handle_type, object),
        (SQL_HANDLE_ENV, HandleObject::Env(_))
            | (SQL_HANDLE_DBC, HandleObject::Dbc(_))
            | (SQL_HANDLE_STMT, HandleObject::Stmt(_))
            | (SQL_HANDLE_DESC, HandleObject::Desc(_))
    )
}

/// The trace configuration of the environment that owns `object`.
fn config_for_object(object: &HandleObject) -> Option<Arc<TraceConfig>> {
    let env = match object {
        HandleObject::Env(env) => Arc::clone(env),
        HandleObject::Dbc(dbc) => handles::get_env(dbc.env())?,
        HandleObject::Stmt(stmt) => {
            let dbc = handles::get_dbc(stmt.connection())?;
            handles::get_env(dbc.env())?
        }
        HandleObject::Desc(desc) => match desc.parent() {
            handles::DescriptorParent::Connection(dbc_id) => {
                let dbc = handles::get_dbc(dbc_id)?;
                handles::get_env(dbc.env())?
            }
            handles::DescriptorParent::Statement(stmt_id) => {
                let stmt = handles::get_stmt(stmt_id)?;
                let dbc = handles::get_dbc(stmt.connection())?;
                handles::get_env(dbc.env())?
            }
        },
    };
    env.trace_config()
}

/// The first diagnostic record's SQLSTATE on `diags`, if any.
fn first_sqlstate(diags: &DiagSink) -> Option<String> {
    diags
        .records()
        .first()
        .map(|record| record.state_str().to_owned())
}

/// Clear the per-call trace context when the wrapper returns or unwinds.
struct CallContextGuard;

impl Drop for CallContextGuard {
    fn drop(&mut self) {
        trace::end_call();
    }
}

/// Run `body` under the call trace for a handle-bearing entrypoint.
///
/// A null, stale, bogus, freed, or wrong-type handle is not traced: the body
/// runs alone and returns `SQL_INVALID_HANDLE`. When the environment has no
/// enabled trace configuration, the body runs alone and `format_args` is never
/// called. Otherwise the line is written after the body returns, including a
/// panic caught by the body's firewall.
pub(super) fn traced_handle(
    function: &'static str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
    format_args: impl FnOnce() -> String,
) -> SQLRETURN {
    let Some(kind) = handle_kind(handle_type) else {
        return body();
    };
    let Some(token) = handles::from_handle(handle) else {
        return body();
    };
    let Some(object) = handles::get(token) else {
        return body();
    };
    if !object_matches(handle_type, &object) {
        return body();
    }
    let Some(config) = config_for_object(&object) else {
        return body();
    };
    if !config.is_enabled() {
        return body();
    }

    let diags = object.diags();
    let handle_text = trace::format_handle(kind, Some(token));
    trace::begin_call(Arc::clone(&config));
    let _context = CallContextGuard;
    let return_code = body();
    let sql_state = first_sqlstate(diags);
    drop(catch_unwind(AssertUnwindSafe(|| {
        let args = format_args();
        let line = trace::format_call_line(
            &trace::format_timestamp(SystemTime::now()),
            crate::platform::current_thread_id(),
            function,
            &handle_text,
            &args,
            return_code,
            sql_state.as_deref(),
        );
        trace::write_call_line(&config, &line);
    })));
    return_code
}

/// Run `body` under the call trace for `SQLAllocHandle(ENV)` and `SQLAllocEnv`.
///
/// These calls have no input handle and no diagnostic handle. On success the
/// wrapper reads `*output_handle` (written by the entrypoint) to find the new
/// environment and its trace configuration; the line has `handle=none:null`
/// and `sqlstate=-`. A failed allocation (including a rolled-back launch or
/// `alloc_env` rejection) is not traced.
pub(super) fn traced_alloc_env(
    function: &'static str,
    output_handle: *mut SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
    format_args: impl FnOnce() -> String,
) -> SQLRETURN {
    let return_code = body();
    if return_code != SQL_SUCCESS || output_handle.is_null() {
        return return_code;
    }
    // SAFETY: the entrypoint wrote `*output_handle` on success and the pointer
    // was checked non-null above.
    let handle = unsafe { *output_handle };
    let Some(token) = handles::from_handle(handle) else {
        return return_code;
    };
    let Some(HandleObject::Env(env)) = handles::get(token) else {
        return return_code;
    };
    let Some(config) = env.trace_config() else {
        return return_code;
    };
    if !config.is_enabled() {
        return return_code;
    }
    drop(catch_unwind(AssertUnwindSafe(|| {
        let args = format_args();
        let line = trace::format_call_line(
            &trace::format_timestamp(SystemTime::now()),
            crate::platform::current_thread_id(),
            function,
            "none:null",
            &args,
            return_code,
            None,
        );
        trace::write_call_line(&config, &line);
    })));
    return_code
}

/// Format a handle argument as `<kind>:<token>` (or `<kind>:null`).
pub(super) fn format_handle_arg(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
    let kind = handle_kind(handle_type).unwrap_or(HandleKind::None);
    trace::format_handle(kind, handles::from_handle(handle))
}

/// Format a pointer argument as `null` or `ptr`.
pub(super) fn pointer<T>(pointer: *const T) -> &'static str {
    trace::pointer_presence(pointer)
}

/// Format an ANSI string argument from the per-call trace context.
pub(super) fn ansi_arg(pointer: *const SQLCHAR, length: i32, key: &str) -> String {
    trace::format_ansi_arg(pointer, length, key)
}

/// Format a wide string argument from the per-call trace context.
pub(super) fn wide_arg(pointer: *const SQLWCHAR, length: i32, key: &str) -> String {
    trace::format_wide_arg(pointer, length, key)
}

/// Format a secret pointer argument as `***` or `null`.
pub(super) fn secret<T>(pointer: *const T) -> &'static str {
    trace::format_secret_presence(pointer)
}

/// Format a statement-text argument for `SQLExecDirect`/`SQLPrepare`.
///
/// A zero or negative length other than `SQL_NTS` is `invalid-length`; the
/// entrypoint rejects it before reading the text.
pub(super) fn statement_ansi_arg(pointer: *const SQLCHAR, length: i32, key: &str) -> String {
    if !pointer.is_null() && length <= 0 && length != i32::from(SQL_NTS) {
        return "invalid-length".to_owned();
    }
    trace::format_ansi_arg(pointer, length, key)
}

/// Format a wide statement-text argument for `SQLExecDirectW`/`SQLPrepareW`.
pub(super) fn statement_wide_arg(pointer: *const SQLWCHAR, length: i32, key: &str) -> String {
    if !pointer.is_null() && length <= 0 && length != i32::from(SQL_NTS) {
        return "invalid-length".to_owned();
    }
    trace::format_wide_arg(pointer, length, key)
}

/// Format a catalog call's filter arguments in order.
///
/// Each entry is `(key, pointer, length)`; `wide` selects the UTF-16LE
/// formatter. The formatter reads only the per-call notes and the pointer
/// values, never the application buffers.
pub(super) fn catalog_filter_args(
    wide: bool,
    filters: &[(&str, *const std::ffi::c_void, SQLSMALLINT)],
) -> String {
    filters
        .iter()
        .map(|(key, pointer, length)| {
            let value = if wide {
                trace::format_wide_arg(
                    pointer.cast::<SQLWCHAR>(),
                    SQLINTEGER::from(*length),
                    key,
                )
            } else {
                trace::format_ansi_arg(
                    pointer.cast::<SQLCHAR>(),
                    SQLINTEGER::from(*length),
                    key,
                )
            };
            format!("{key}={value}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a connection attribute is a host-owned integer attribute.
///
/// These are the attributes the host itself stores or gates as scalar values:
/// the connection-dead report, the packet-size post-connect gate, and the
/// login/connection timeout deadline mirrors. Every other attribute is logged
/// as a pointer and length without dereferencing it.
pub(super) fn is_host_owned_integer_connect_attr(attribute: SQLINTEGER) -> bool {
    matches!(
        attribute,
        SQL_ATTR_CONNECTION_DEAD
            | SQL_ATTR_PACKET_SIZE
            | SQL_ATTR_LOGIN_TIMEOUT
            | SQL_ATTR_CONNECTION_TIMEOUT
    )
}

/// Whether a statement attribute is a host-owned integer attribute.
///
/// These are the scalar attributes the host stores in the statement or its
/// descriptor headers. Pointer-valued host-owned attributes (row bind offset,
/// row status, rows fetched, bookmark pointer, descriptor handles) and every
/// forwarded attribute are logged as a pointer and length without
/// dereferencing them.
pub(super) fn is_host_owned_integer_stmt_attr(attribute: SQLINTEGER) -> bool {
    matches!(
        attribute,
        SQL_ATTR_MAX_ROWS
            | SQL_ATTR_KEYSET_SIZE
            | SQL_ATTR_QUERY_TIMEOUT
            | SQL_ATTR_RETRIEVE_DATA
            | SQL_ATTR_CURSOR_TYPE
            | SQL_ATTR_CURSOR_SCROLLABLE
            | SQL_ATTR_CURSOR_SENSITIVITY
            | SQL_ATTR_CONCURRENCY
            | SQL_ATTR_ROW_BIND_TYPE
            | SQL_ATTR_ROW_ARRAY_SIZE
            | SQL_ROWSET_SIZE
            | SQL_ATTR_ROW_NUMBER
            | SQL_ATTR_USE_BOOKMARKS
    )
}

/// Format a `SQLSetConnectAttr`/`SQLSetConnectAttrW` argument list.
pub(super) fn set_connect_attr_args(
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
    wide: bool,
) -> String {
    if attribute == SQL_ATTR_CURRENT_CATALOG {
        let text = if value_pointer.is_null() {
            "null".to_owned()
        } else if string_length < 0 && string_length != SQLINTEGER::from(SQL_NTS) {
            "invalid-length".to_owned()
        } else if wide && string_length >= 0 && string_length % 2 != 0 {
            "invalid-length".to_owned()
        } else {
            match trace::noted_string("value") {
                Some(text) => trace::format_string(&text),
                None => "ptr".to_owned(),
            }
        };
        format!("attr={attribute} value={text}")
    } else if is_host_owned_integer_connect_attr(attribute) {
        format!("attr={attribute} value={}", value_pointer as isize)
    } else {
        format!(
            "attr={attribute} value={} length={string_length}",
            pointer(value_pointer)
        )
    }
}

/// Format a `SQLSetStmtAttr`/`SQLSetStmtAttrW` argument list.
pub(super) fn set_stmt_attr_args(
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> String {
    if is_host_owned_integer_stmt_attr(attribute) {
        format!("attr={attribute} value={}", value_pointer as isize)
    } else {
        format!(
            "attr={attribute} value={} length={string_length}",
            pointer(value_pointer)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_kind_maps_the_four_handle_types() {
        assert_eq!(handle_kind(SQL_HANDLE_ENV), Some(HandleKind::Env));
        assert_eq!(handle_kind(SQL_HANDLE_DBC), Some(HandleKind::Dbc));
        assert_eq!(handle_kind(SQL_HANDLE_STMT), Some(HandleKind::Stmt));
        assert_eq!(handle_kind(SQL_HANDLE_DESC), Some(HandleKind::Desc));
        assert_eq!(handle_kind(0), None);
        assert_eq!(handle_kind(99), None);
    }

    #[test]
    fn host_owned_attribute_sets_are_scalar_only() {
        assert!(is_host_owned_integer_connect_attr(SQL_ATTR_CONNECTION_DEAD));
        assert!(is_host_owned_integer_connect_attr(SQL_ATTR_PACKET_SIZE));
        assert!(is_host_owned_integer_connect_attr(SQL_ATTR_LOGIN_TIMEOUT));
        assert!(is_host_owned_integer_connect_attr(
            SQL_ATTR_CONNECTION_TIMEOUT
        ));
        assert!(!is_host_owned_integer_connect_attr(
            SQL_ATTR_CURRENT_CATALOG
        ));
        assert!(!is_host_owned_integer_connect_attr(SQL_ATTR_QUIET_MODE));

        assert!(is_host_owned_integer_stmt_attr(SQL_ATTR_MAX_ROWS));
        assert!(is_host_owned_integer_stmt_attr(SQL_ATTR_QUERY_TIMEOUT));
        assert!(is_host_owned_integer_stmt_attr(SQL_ATTR_ROW_ARRAY_SIZE));
        assert!(is_host_owned_integer_stmt_attr(SQL_ROWSET_SIZE));
        assert!(!is_host_owned_integer_stmt_attr(
            SQL_ATTR_ROW_STATUS_PTR
        ));
        assert!(!is_host_owned_integer_stmt_attr(SQL_ATTR_FETCH_BOOKMARK_PTR));
        assert!(!is_host_owned_integer_stmt_attr(SQL_ATTR_APP_ROW_DESC));
    }
}
