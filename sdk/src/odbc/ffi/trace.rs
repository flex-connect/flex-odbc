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
pub(crate) fn handle_kind(handle_type: SQLSMALLINT) -> Option<HandleKind> {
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

/// The trace configuration of the session that owns `object`.
pub(crate) fn config_for_object(object: &HandleObject) -> Option<Arc<TraceConfig>> {
    match object {
        HandleObject::Env(env) => env.trace_config(),
        HandleObject::Dbc(dbc) => dbc.trace_config(),
        HandleObject::Stmt(stmt) => stmt.connection().trace_config(),
        HandleObject::Desc(desc) => match desc.parent() {
            handles::DescriptorParent::Connection(dbc) => dbc.trace_config(),
            handles::DescriptorParent::Statement(stmt_id) => {
                handles::get_stmt(stmt_id)?.connection().trace_config()
            }
        },
    }
}

/// The first diagnostic record's SQLSTATE on `diags`, if any.
pub(crate) fn first_sqlstate(diags: &DiagSink) -> Option<String> {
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
pub(crate) fn traced_handle(
    function: &'static str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
    format_args: impl FnOnce() -> String,
) -> SQLRETURN {
    let _function = crate::odbc::async_exec::enter_function(
        crate::odbc::async_exec::EntryFunction::from_name(function),
    );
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
pub(crate) fn traced_alloc_env(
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
pub(crate) fn format_handle_arg(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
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
                trace::format_wide_arg(pointer.cast::<SQLWCHAR>(), SQLINTEGER::from(*length), key)
            } else {
                trace::format_ansi_arg(pointer.cast::<SQLCHAR>(), SQLINTEGER::from(*length), key)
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
        } else if (string_length < 0 && string_length != SQLINTEGER::from(SQL_NTS))
            || (wide && string_length >= 0 && string_length % 2 != 0)
        {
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
    use crate::odbc::ffi::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use crate::config::test_support::TestDriverKey;
    use crate::config::{DriverConfig, GrpcAuthKeys, REGISTRY_TRACE_FILE};
    use crate::odbc::convert::types::SQL_VARCHAR;
    use crate::odbc::diag::SqlState;
    use crate::odbc::handles::{DbcId, EnvId, StmtId, WireConnId};

    fn ansi(text: &str) -> Vec<SQLCHAR> {
        let mut bytes: Vec<SQLCHAR> = text.bytes().collect();
        bytes.push(0);
        bytes
    }

    fn wide(text: &str) -> Vec<SQLWCHAR> {
        let mut units: Vec<SQLWCHAR> = text.encode_utf16().collect();
        units.push(0);
        units
    }

    fn assert_contains(haystack: &str, needle: &str) {
        assert!(
            haystack.contains(needle),
            "expected substring missing from trace line"
        );
    }

    fn assert_not_contains(haystack: &str, needle: &str) {
        assert!(
            !haystack.contains(needle),
            "unexpected substring present in trace line"
        );
    }

    fn read_lines(path: &Path) -> Vec<String> {
        crate::trace::flush_writer();
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn trace_config(path: &Path) -> DriverConfig {
        let mut config = DriverConfig::test_grpc("https://127.0.0.1:1", GrpcAuthKeys::default());
        config.trace_file = Some(path.to_path_buf());
        config
    }

    /// A host-only environment with tracing installed, plus lazily allocated
    /// children freed in reverse order on drop.
    struct Traced {
        _temp: tempfile::TempDir,
        _key: TestDriverKey,
        env_handle: SQLHANDLE,
        env_id: EnvId,
        path: PathBuf,
        children: RefCell<Vec<(SQLSMALLINT, SQLHANDLE)>>,
    }

    impl Traced {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let key = TestDriverKey::empty();
            let mut env_handle: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env_handle` is writable and the input handle is null.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env_handle) },
                SQL_SUCCESS
            );
            let env_id = EnvId::from(handles::from_handle(env_handle).expect("env token"));
            let env = handles::get_env(env_id).expect("env");
            env.install_trace_config(&trace_config(&path));
            Self {
                _temp: temp,
                _key: key,
                env_handle,
                env_id,
                path,
                children: RefCell::new(Vec::new()),
            }
        }

        fn env(&self) -> SQLHANDLE {
            self.env_handle
        }

        fn dbc(&self) -> SQLHANDLE {
            let dbc_id = handles::alloc_dbc(self.env_id, WireConnId::new(1)).expect("dbc");
            let handle = handles::to_handle(dbc_id.get());
            self.children.borrow_mut().push((SQL_HANDLE_DBC, handle));
            handle
        }

        fn connected_dbc(&self) -> SQLHANDLE {
            let handle = self.dbc();
            let dbc_id = DbcId::from(handles::from_handle(handle).expect("dbc token"));
            handles::get_dbc(dbc_id).expect("dbc").mark_connected();
            handle
        }

        fn stmt(&self, dbc: SQLHANDLE) -> SQLHANDLE {
            let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
            let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
            let handle = handles::to_handle(stmt_id.get());
            self.children.borrow_mut().push((SQL_HANDLE_STMT, handle));
            handle
        }

        fn desc(&self, dbc: SQLHANDLE) -> SQLHANDLE {
            let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
            let desc_id = handles::alloc_desc(dbc_id).expect("desc");
            let handle = handles::to_handle(desc_id.get());
            self.children.borrow_mut().push((SQL_HANDLE_DESC, handle));
            handle
        }

        fn reset_trace(&self) {
            crate::trace::flush_writer();
            drop(std::fs::remove_file(&self.path));
            drop(std::fs::remove_file(format!("{}.1", self.path.display())));
        }

        fn lines(&self) -> Vec<String> {
            read_lines(&self.path)
        }

        fn last_line(&self) -> String {
            self.lines().pop().expect("a trace line")
        }
    }

    impl Drop for Traced {
        fn drop(&mut self) {
            for (handle_type, handle) in self.children.borrow().iter().rev() {
                let _ = handles::free(*handle_type, *handle);
            }
            let _ = handles::free(SQL_HANDLE_ENV, self.env_handle);
        }
    }

    fn traced_key(path: &Path) -> TestDriverKey {
        let key = TestDriverKey::new();
        key.set(crate::config::REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(
            crate::config::REGISTRY_TRANSPORT_ENDPOINT,
            "https://127.0.0.1:1",
        );
        let missing_token = path.with_extension("missing-token");
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &missing_token.display().to_string(),
        );
        key.set(REGISTRY_TRACE_FILE, &path.display().to_string());
        key
    }

    struct PanicOnFreeReset;
    impl Drop for PanicOnFreeReset {
        fn drop(&mut self) {
            super::super::allocation::set_panic_on_free(false);
        }
    }

    struct EstablishPanicReset;
    impl Drop for EstablishPanicReset {
        fn drop(&mut self) {
            super::super::allocation::set_panic_after_establish(false);
        }
    }

    struct AllocDbcPanicReset;
    impl Drop for AllocDbcPanicReset {
        fn drop(&mut self) {
            crate::odbc::connect::set_panic_after_alloc_dbc(false);
        }
    }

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
        assert!(!is_host_owned_integer_stmt_attr(SQL_ATTR_ROW_STATUS_PTR));
        assert!(!is_host_owned_integer_stmt_attr(
            SQL_ATTR_FETCH_BOOKMARK_PTR
        ));
        assert!(!is_host_owned_integer_stmt_attr(SQL_ATTR_APP_ROW_DESC));
    }

    #[test]
    fn trace_wrapper_sits_outside_guard_with_handle_and_catches_its_own_panics() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        traced.reset_trace();
        let rc = traced_handle(
            "SQLTest",
            SQL_HANDLE_DBC,
            dbc,
            || SQL_SUCCESS,
            || panic!("test panic in trace formatter"),
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert!(
            traced.lines().is_empty(),
            "a panicking formatter writes no line"
        );
    }

    #[test]
    fn panic_in_entrypoint_yields_sql_error_and_hy000_when_handle_has_diagnostic_sink() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        traced.reset_trace();
        let _reset = PanicOnFreeReset;
        super::super::allocation::set_panic_on_free(true);
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFreeHandle(SQL_HANDLE_STMT, stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLFreeHandle handle=stmt:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY000");
        let stmt_id = StmtId::from(handles::from_handle(stmt).expect("stmt token"));
        let statement = handles::get_stmt(stmt_id).expect("stmt still live");
        assert_eq!(statement.diags().records()[0].state_str(), "HY000");
    }

    #[test]
    fn panic_in_sql_alloc_handle_env_or_2x_wrappers_has_sqlstate_dash() {
        // SQLAllocHandle(ENV) panics before establish_sidecar, so no trace
        // configuration exists and no line is written.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let _reset = EstablishPanicReset;
            super::super::allocation::set_panic_after_establish(true);
            let mut handle: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `handle` is writable and the input handle is null.
            let rc = unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) };
            assert_eq!(rc, SQL_ERROR);
            assert!(handle.is_null());
            assert!(!path.exists(), "a failed ENV allocation is not traced");
        }

        // SQLFreeEnv and SQLFreeConnect use `guard_with_handle_allow_poisoned`;
        // a panic poisons the handle and logs its HY000 diagnostic.
        {
            let traced = Traced::new();
            let dbc = traced.dbc();
            traced.reset_trace();
            let _reset = PanicOnFreeReset;
            super::super::allocation::set_panic_on_free(true);
            // SAFETY: `dbc` is live.
            let rc = unsafe { SQLFreeConnect(dbc) };
            assert_eq!(rc, SQL_ERROR);
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeConnect handle=dbc:");
            assert_contains(&line, "rc=SQL_ERROR sqlstate=HY000");

            traced.reset_trace();
            // SAFETY: the environment handle is live.
            let rc = unsafe { SQLFreeEnv(traced.env()) };
            assert_eq!(rc, SQL_ERROR);
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeEnv handle=env:");
            assert_contains(&line, "rc=SQL_ERROR sqlstate=HY000");
        }

        // SQLAllocConnect uses `guard_with_handle` on the environment handle; a
        // panic after the DBC allocation is rolled back, poisons the
        // environment, and logs its HY000 diagnostic.
        {
            let traced = Traced::new();
            traced.reset_trace();
            let _reset = AllocDbcPanicReset;
            crate::odbc::connect::set_panic_after_alloc_dbc(true);
            let mut dbc: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `dbc` is writable and the environment handle is live.
            let rc = unsafe { SQLAllocConnect(traced.env(), &mut dbc) };
            assert_eq!(rc, SQL_ERROR);
            assert!(dbc.is_null());
            let line = traced.last_line();
            assert_contains(&line, "SQLAllocConnect handle=env:");
            assert_contains(&line, "rc=SQL_ERROR sqlstate=HY000");
        }
    }

    #[test]
    fn trace_write_never_changes_the_return_code_or_posts_a_diagnostic() {
        let temp = tempfile::tempdir().expect("tempdir");
        let key = TestDriverKey::empty();
        let mut env_handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `env_handle` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env_handle) },
            SQL_SUCCESS
        );
        let env_id = EnvId::from(handles::from_handle(env_handle).expect("env token"));
        let env = handles::get_env(env_id).expect("env");
        let mut config = DriverConfig::test_grpc("https://127.0.0.1:1", GrpcAuthKeys::default());
        // A directory cannot be opened as a trace file.
        config.trace_file = Some(temp.path().to_path_buf());
        env.install_trace_config(&config);
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(1)).expect("dbc");
        let dbc = handles::to_handle(dbc_id.get());
        // SAFETY: `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let dbc_obj = handles::get_dbc(dbc_id).expect("dbc");
        assert!(dbc_obj.diags().records().is_empty());
        let _ = handles::free(SQL_HANDLE_DBC, dbc);
        let _ = handles::free(SQL_HANDLE_ENV, env_handle);
        drop(key);
    }

    #[test]
    fn trace_formatter_runs_only_when_tracing_is_enabled() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        let env = handles::get_env(traced.env_id).expect("env");
        env.install_trace_config(&DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            GrpcAuthKeys::default(),
        ));
        let called = Cell::new(false);
        let rc = traced_handle(
            "SQLTest",
            SQL_HANDLE_DBC,
            dbc,
            || SQL_SUCCESS,
            || {
                called.set(true);
                String::new()
            },
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert!(!called.get(), "the formatter must not run when disabled");
        assert!(!traced.path.exists(), "no file is created");
    }

    fn collect_rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read ffi dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                collect_rust_sources(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    fn wrapper_names(text: &str) -> Vec<String> {
        let mut names = Vec::new();
        for marker in ["traced_handle(", "traced_alloc_env("] {
            let mut rest = text;
            while let Some(index) = rest.find(marker) {
                rest = &rest[index + marker.len()..];
                let trimmed = rest.trim_start();
                let Some(after_quote) = trimmed.strip_prefix('"') else {
                    continue;
                };
                if let Some(end) = after_quote.find('"') {
                    names.push(after_quote[..end].to_owned());
                }
            }
        }
        names
    }

    #[test]
    fn every_exported_entrypoint_writes_one_line_under_its_own_name() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let symbols_path = root.join("abi-tests").join("exported-symbols.txt");
        let symbols: Vec<String> = std::fs::read_to_string(&symbols_path)
            .expect("read exported symbols")
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_owned)
            .collect();
        assert_eq!(
            symbols.len(),
            96,
            "the exported symbol list is the contract"
        );

        let ffi_dir = root.join("src").join("odbc").join("ffi");
        let mut sources = Vec::new();
        collect_rust_sources(&ffi_dir, &mut sources);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for source in sources {
            if source.ends_with("trace.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&source).expect("read source");
            let text = text.split("mod tests {").next().unwrap_or(&text);
            for name in wrapper_names(text) {
                *counts.entry(name).or_default() += 1;
            }
        }
        for symbol in &symbols {
            let count = counts.get(symbol).copied().unwrap_or(0);
            if symbol == "SQLAllocHandle" {
                assert_eq!(count, 2, "SQLAllocHandle has the ENV and non-ENV wrappers");
            } else {
                assert_eq!(count, 1, "{symbol} must have exactly one trace wrapper");
            }
        }
    }

    #[test]
    fn delegating_wrappers_emit_one_line_under_the_caller_name() {
        {
            let traced = Traced::new();
            let dbc = traced.connected_dbc();
            let stmt = traced.stmt(dbc);

            traced.reset_trace();
            // SAFETY: `stmt` is live.
            assert_eq!(unsafe { SQLCancel(stmt) }, SQL_SUCCESS);
            let lines = traced.lines();
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLCancel handle=stmt:");
            assert_not_contains(&lines[0], "SQLCancelHandle");

            let free_dbc = traced.dbc();
            traced.reset_trace();
            // SAFETY: `free_dbc` is live.
            assert_eq!(unsafe { SQLFreeConnect(free_dbc) }, SQL_SUCCESS);
            let lines = traced.lines();
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLFreeConnect handle=dbc:");
            assert_not_contains(&lines[0], "SQLFreeHandle");
        }
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let mut env: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env` is writable.
            assert_eq!(unsafe { SQLAllocEnv(&mut env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocEnv handle=none:null");
            assert_not_contains(&lines[0], "SQLAllocHandle");

            // SAFETY: `env` is live.
            assert_eq!(unsafe { SQLFreeEnv(env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 2);
            assert_contains(&lines[1], "SQLFreeEnv handle=env:");
            assert_not_contains(&lines[1], "SQLFreeHandle");
        }
        {
            let traced = Traced::new();
            traced.reset_trace();
            let mut dbc: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `dbc` is writable and the environment handle is live.
            assert_eq!(
                unsafe { SQLAllocConnect(traced.env(), &mut dbc) },
                SQL_SUCCESS
            );
            let lines = traced.lines();
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocConnect handle=env:");
            assert_not_contains(&lines[0], "SQLAllocHandle");
            // SAFETY: `dbc` is live.
            assert_eq!(unsafe { SQLFreeConnect(dbc) }, SQL_SUCCESS);
        }
    }

    #[test]
    fn sql_cancel_and_cancel_handle_log_the_handle_kind() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let desc = traced.desc(dbc);

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        assert_eq!(unsafe { SQLCancel(stmt) }, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLCancel handle=stmt:");
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLCancelHandle handle=dbc:");
        assert_contains(&line, "args=[handle_type=2]");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        assert_eq!(
            unsafe { SQLCancelHandle(SQL_HANDLE_STMT, stmt) },
            SQL_SUCCESS
        );
        let line = traced.last_line();
        assert_contains(&line, "SQLCancelHandle handle=stmt:");

        traced.reset_trace();
        // SAFETY: the environment handle is live.
        assert_eq!(
            unsafe { SQLCancelHandle(SQL_HANDLE_ENV, traced.env()) },
            SQL_ERROR
        );
        let line = traced.last_line();
        assert_contains(&line, "SQLCancelHandle handle=env:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY092");

        traced.reset_trace();
        // SAFETY: `desc` is live.
        assert_eq!(unsafe { SQLCancelHandle(SQL_HANDLE_DESC, desc) }, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLCancelHandle handle=desc:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY092");
    }

    #[test]
    fn sql_end_tran_logs_the_handle_type() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        assert_eq!(
            unsafe { SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT) },
            SQL_SUCCESS
        );
        let line = traced.last_line();
        assert_contains(&line, "SQLEndTran handle=dbc:");
        assert_contains(&line, "args=[handle_type=2 completion_type=0]");

        traced.reset_trace();
        // SAFETY: the environment handle is live.
        assert_eq!(
            unsafe { SQLEndTran(SQL_HANDLE_ENV, traced.env(), SQL_COMMIT) },
            SQL_SUCCESS
        );
        let line = traced.last_line();
        assert_contains(&line, "SQLEndTran handle=env:");
        assert_contains(&line, "args=[handle_type=1 completion_type=0]");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        assert_eq!(
            unsafe { SQLEndTran(SQL_HANDLE_STMT, stmt, SQL_COMMIT) },
            SQL_ERROR
        );
        let line = traced.last_line();
        assert_contains(&line, "SQLEndTran handle=stmt:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY092");
    }

    #[test]
    fn sql_alloc_handle_and_free_handle_log_the_handle_kind() {
        {
            let traced = Traced::new();
            let dbc = traced.connected_dbc();

            traced.reset_trace();
            let mut new_dbc: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `new_dbc` is writable and the environment handle is live.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_DBC, traced.env(), &mut new_dbc) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLAllocHandle handle=env:");
            assert_contains(&line, "args=[handle_type=2 output_handle=ptr]");

            traced.reset_trace();
            let mut new_stmt: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `new_stmt` is writable and `dbc` is live.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc, &mut new_stmt) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLAllocHandle handle=dbc:");
            assert_contains(&line, "args=[handle_type=3 output_handle=ptr]");

            traced.reset_trace();
            let mut new_desc: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `new_desc` is writable and `dbc` is live.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_DESC, dbc, &mut new_desc) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLAllocHandle handle=dbc:");
            assert_contains(&line, "args=[handle_type=4 output_handle=ptr]");

            traced.reset_trace();
            // SAFETY: `new_stmt` is live.
            assert_eq!(
                unsafe { SQLFreeHandle(SQL_HANDLE_STMT, new_stmt) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeHandle handle=stmt:");
            assert_contains(&line, "args=[handle_type=3]");

            traced.reset_trace();
            // SAFETY: `new_desc` is live.
            assert_eq!(
                unsafe { SQLFreeHandle(SQL_HANDLE_DESC, new_desc) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeHandle handle=desc:");
            assert_contains(&line, "args=[handle_type=4]");

            traced.reset_trace();
            // SAFETY: `new_dbc` is live.
            assert_eq!(
                unsafe { SQLFreeHandle(SQL_HANDLE_DBC, new_dbc) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeHandle handle=dbc:");
            assert_contains(&line, "args=[handle_type=2]");
        }

        // SQLAllocHandle(ENV) logs handle=none:null on success.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let mut env: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env` is writable.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env) },
                SQL_SUCCESS
            );
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocHandle handle=none:null");
            assert_contains(&lines[0], "args=[handle_type=1 output_handle=ptr]");
            assert_contains(&lines[0], "rc=SQL_SUCCESS sqlstate=-");

            // SQLFreeHandle(ENV) logs handle=env:<token>.
            // SAFETY: `env` is live.
            assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 2);
            assert_contains(&lines[1], "SQLFreeHandle handle=env:");
            assert_contains(&lines[1], "args=[handle_type=1]");
        }
    }

    #[test]
    fn sql_alloc_connect_free_connect_alloc_env_free_env_log_the_handle_kind() {
        {
            let traced = Traced::new();
            traced.reset_trace();
            let mut dbc: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `dbc` is writable and the environment handle is live.
            assert_eq!(
                unsafe { SQLAllocConnect(traced.env(), &mut dbc) },
                SQL_SUCCESS
            );
            let line = traced.last_line();
            assert_contains(&line, "SQLAllocConnect handle=env:");
            assert_contains(&line, "args=[connection_handle=ptr]");

            traced.reset_trace();
            // SAFETY: `dbc` is live.
            assert_eq!(unsafe { SQLFreeConnect(dbc) }, SQL_SUCCESS);
            let line = traced.last_line();
            assert_contains(&line, "SQLFreeConnect handle=dbc:");
            assert_contains(&line, "args=[]");
        }

        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let mut env: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env` is writable.
            assert_eq!(unsafe { SQLAllocEnv(&mut env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocEnv handle=none:null");
            assert_contains(&lines[0], "args=[output_handle=ptr]");

            // SAFETY: `env` is live.
            assert_eq!(unsafe { SQLFreeEnv(env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 2);
            assert_contains(&lines[1], "SQLFreeEnv handle=env:");
            assert_contains(&lines[1], "args=[]");
        }
    }

    #[test]
    fn sql_connect_logs_dsn_user_and_auth_sentinel() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        let mut server = ansi("DSN_SENTINEL");
        let mut user = ansi("USER_SENTINEL");
        let mut auth = ansi("AUTH_SENTINEL");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLConnect(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                auth.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "server_name=\"DSN_SENTINEL\"");
        assert_contains(&line, "user_name=\"USER_SENTINEL\"");
        assert_contains(&line, "auth=***");
        assert_not_contains(&line, "AUTH_SENTINEL");

        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLConnect(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "auth=null");

        let mut server_w = wide("DSN_SENTINEL");
        let mut user_w = wide("USER_SENTINEL");
        let mut auth_w = wide("AUTH_SENTINEL");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLConnectW(
                dbc,
                server_w.as_mut_ptr(),
                SQL_NTS,
                user_w.as_mut_ptr(),
                SQL_NTS,
                auth_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "server_name=\"DSN_SENTINEL\"");
        assert_contains(&line, "user_name=\"USER_SENTINEL\"");
        assert_contains(&line, "auth=***");
        assert_not_contains(&line, "AUTH_SENTINEL");
    }

    #[test]
    fn sql_driver_connect_logs_the_redacted_connection_string_and_never_reads_the_output() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        let mut input = ansi("DSN=DSN_SENTINEL;UID=u;PWD=secret-sentinel;DATABASE=db");
        let mut output = ansi("OUTPUT_SENTINEL");
        let mut output_length: SQLSMALLINT = 0;
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLDriverConnect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                SQL_NTS,
                output.as_mut_ptr(),
                output.len() as SQLSMALLINT,
                &mut output_length,
                SQL_DRIVER_NOPROMPT,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "in_connection_string=\"DSN=DSN_SENTINEL;UID=u;PWD=***;DATABASE=db\"",
        );
        assert_contains(&line, "out_connection_string=ptr");
        assert_contains(&line, "string_length_2_ptr=ptr");
        assert_not_contains(&line, "secret-sentinel");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        let mut input_w = wide("DSN=DSN_SENTINEL;UID=u;PWD=secret-sentinel;DATABASE=db");
        let mut output_w = wide("OUTPUT_SENTINEL");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLDriverConnectW(
                dbc,
                std::ptr::null_mut(),
                input_w.as_mut_ptr(),
                SQL_NTS,
                output_w.as_mut_ptr(),
                output_w.len() as SQLSMALLINT,
                &mut output_length,
                SQL_DRIVER_NOPROMPT,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "in_connection_string=\"DSN=DSN_SENTINEL;UID=u;PWD=***;DATABASE=db\"",
        );
        assert_not_contains(&line, "secret-sentinel");
        assert_not_contains(&line, "OUTPUT_SENTINEL");
    }

    #[test]
    fn sql_driver_connect_malformed_connection_string_logs_unparseable() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        let mut input = ansi("PWD=secret-sentinel;UID=u;PWD={unterminated");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLDriverConnect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                SQL_DRIVER_NOPROMPT,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "in_connection_string=\"<unparseable>\"");
        assert_not_contains(&line, "secret-sentinel");
    }

    #[test]
    fn sql_bind_parameter_never_reads_the_bound_value_or_indicator() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut value = ansi("BOUND_VALUE_SENTINEL");
        let mut indicator: SQLLEN = 0;
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLBindParameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                value.as_mut_ptr().cast(),
                value.len() as SQLLEN,
                &mut indicator,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "parameter_number=1 input_output_type=1 value_type=1 parameter_type=12 column_size=10 decimal_digits=0 value=ptr",
        );
        assert_contains(&line, "indicator=ptr");
        assert_not_contains(&line, "BOUND_VALUE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLBindParameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=null");
        assert_contains(&line, "indicator=null");
    }

    #[test]
    fn sql_put_data_never_reads_the_data_buffer() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut data = ansi("PUT_DATA_SENTINEL");
        traced.reset_trace();
        // SAFETY: `data` is valid and `stmt` is live.
        let rc = unsafe { SQLPutData(stmt, data.as_mut_ptr().cast(), data.len() as SQLLEN) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, &format!("data=ptr length={}", data.len()));
        assert_not_contains(&line, "PUT_DATA_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLPutData(stmt, std::ptr::null_mut(), 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "data=null length=0");
    }

    #[test]
    fn sql_param_data_never_dereferences_value_ptr_ptr() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut sentinel = ansi("PARAM_DATA_SENTINEL");
        let mut value_ptr: SQLPOINTER = sentinel.as_mut_ptr().cast();
        traced.reset_trace();
        // SAFETY: `value_ptr` is writable and `stmt` is live.
        let rc = unsafe { SQLParamData(stmt, &mut value_ptr) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "value_ptr_ptr=ptr");
        assert_not_contains(&line, "PARAM_DATA_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLParamData(stmt, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "value_ptr_ptr=null");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn output_buffers_are_logged_as_ptr_or_null_and_never_read() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let desc = traced.desc(dbc);
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut out_w = wide("OUTPUT_SENTINEL");
        let mut state_out = ansi("STATE_SENTINEL");
        let mut state_out_w = wide("STATE_SENTINEL");
        let mut msg_out = ansi("MSG_SENTINEL");
        msg_out.resize(64, 0);
        let mut msg_out_w = wide("MSG_SENTINEL");
        msg_out_w.resize(64, 0);
        let mut small: SQLSMALLINT = 0;
        let mut name_len: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut sub_type: SQLSMALLINT = 0;
        let mut precision: SQLSMALLINT = 0;
        let mut scale: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        let mut int_out: SQLINTEGER = 0;
        let mut length_out: SQLINTEGER = 0;
        let mut len_out: SQLLEN = 0;
        let mut ulen_out: SQLULEN = 0;
        let mut ushort_out: SQLUSMALLINT = 0;
        let mut status_out: [SQLUSMALLINT; 1] = [0];

        // SQLGetInfo / SQLGetInfoW
        traced.reset_trace();
        // SAFETY: `out` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetInfo(
                dbc,
                SQL_DRIVER_NAME,
                out.as_mut_ptr().cast(),
                out.len() as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "info_value=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `out_w` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetInfoW(
                dbc,
                SQL_DRIVER_NAME,
                out_w.as_mut_ptr().cast(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "info_value=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLGetFunctions
        traced.reset_trace();
        // SAFETY: `ushort_out` is writable and `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, &mut ushort_out) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "supported_ptr=ptr");

        // SQLGetConnectAttr / SQLGetConnectAttrW
        traced.reset_trace();
        // SAFETY: `int_out` and `length_out` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                (&mut int_out as *mut SQLINTEGER).cast(),
                4,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");
        assert_contains(&line, "string_length=ptr");

        traced.reset_trace();
        // SAFETY: `int_out` and `length_out` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttrW(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                (&mut int_out as *mut SQLINTEGER).cast(),
                4,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");

        // SQLGetStmtAttr / SQLGetStmtAttrW
        traced.reset_trace();
        // SAFETY: `ulen_out` and `length_out` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut ulen_out as *mut SQLULEN).cast(),
                0,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");
        assert_contains(&line, "string_length=ptr");

        traced.reset_trace();
        // SAFETY: `ulen_out` and `length_out` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetStmtAttrW(
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut ulen_out as *mut SQLULEN).cast(),
                0,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");

        // SQLGetEnvAttr
        traced.reset_trace();
        // SAFETY: `int_out` and `length_out` are writable and the env is live.
        let rc = unsafe {
            SQLGetEnvAttr(
                traced.env(),
                SQL_ATTR_ODBC_VERSION,
                (&mut int_out as *mut SQLINTEGER).cast(),
                4,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");
        assert_contains(&line, "string_length=ptr");

        // SQLGetDiagRec / SQLGetDiagRecW / SQLGetDiagField / SQLGetDiagFieldW
        let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
        let dbc_obj = handles::get_dbc(dbc_id).expect("dbc");
        dbc_obj
            .diags()
            .set(SqlState::GeneralError, 0, "DIAG_MESSAGE_SENTINEL");
        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state_out.as_mut_ptr(),
                &mut int_out,
                msg_out.as_mut_ptr(),
                msg_out.len() as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sql_state=ptr");
        assert_contains(&line, "native_error=ptr");
        assert_contains(&line, "message_text=ptr");
        assert_contains(&line, "text_length=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRecW(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state_out_w.as_mut_ptr(),
                &mut int_out,
                msg_out_w.as_mut_ptr(),
                (msg_out_w.len() * 2) as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "message_text=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `msg_out` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                msg_out.as_mut_ptr().cast(),
                msg_out.len() as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "diag_info=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `msg_out_w` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                msg_out_w.as_mut_ptr().cast(),
                (msg_out_w.len() * 2) as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "diag_info=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        // SQLDescribeCol / SQLDescribeColW / SQLColAttribute / SQLColAttributeW
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeCol(
                stmt,
                1,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut ulen_out,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_name=ptr");
        assert_contains(&line, "name_length=ptr");
        assert_contains(&line, "data_type=ptr");
        assert_contains(&line, "column_size=ptr");
        assert_contains(&line, "decimal_digits=ptr");
        assert_contains(&line, "nullable=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeColW(
                stmt,
                1,
                out_w.as_mut_ptr(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut ulen_out,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_NAME,
                out.as_mut_ptr().cast(),
                out.len() as SQLSMALLINT,
                &mut name_len,
                &mut len_out,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "character_attribute=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_contains(&line, "numeric_attribute=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLColAttributeW(
                stmt,
                1,
                SQL_DESC_NAME,
                out_w.as_mut_ptr().cast(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut name_len,
                &mut len_out,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "character_attribute=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLGetData
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                out.as_mut_ptr().cast(),
                out.len() as SQLLEN,
                &mut len_out,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "target_value=ptr");
        assert_contains(&line, "length_or_indicator=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLFetch / SQLFetchScroll / SQLExtendedFetch
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFetch(stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLFetch handle=stmt:");
        assert_contains(&line, "args=[]");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFetchScroll(stmt, SQL_FETCH_NEXT, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "fetch_orientation=1 fetch_offset=0");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLExtendedFetch(
                stmt,
                SQL_FETCH_NEXT as SQLUSMALLINT,
                0,
                &mut ulen_out,
                status_out.as_mut_ptr(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=ptr");
        assert_contains(&line, "row_status_array=ptr");

        // SQLGetDescField / SQLGetDescFieldW / SQLGetDescRec / SQLGetDescRecW
        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescField(
                desc,
                0,
                SQL_DESC_COUNT as SQLSMALLINT,
                (&mut int_out as *mut SQLINTEGER).cast(),
                0,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");
        assert_contains(&line, "string_length=ptr");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescFieldW(
                desc,
                0,
                SQL_DESC_COUNT as SQLSMALLINT,
                (&mut int_out as *mut SQLINTEGER).cast(),
                0,
                &mut length_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=ptr");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescRec(
                desc,
                1,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut sub_type,
                &mut len_out,
                &mut precision,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(&line, "name=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_contains(&line, "type=ptr");
        assert_contains(&line, "sub_type=ptr");
        assert_contains(&line, "length=ptr");
        assert_contains(&line, "precision=ptr");
        assert_contains(&line, "scale=ptr");
        assert_contains(&line, "nullable=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescRecW(
                desc,
                1,
                out_w.as_mut_ptr(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut sub_type,
                &mut len_out,
                &mut precision,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(&line, "name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLGetCursorName / SQLGetCursorNameW
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetCursorName(
                stmt,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_len,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=ptr");
        assert_contains(&line, "name_length=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetCursorNameW(
                stmt,
                out_w.as_mut_ptr(),
                out_w.len() as SQLSMALLINT,
                &mut name_len,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLNativeSql / SQLNativeSqlW
        let mut input = ansi("SELECT 1");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSql(
                dbc,
                input.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                out.as_mut_ptr(),
                out.len() as SQLINTEGER,
                &mut int_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "out_statement_text=ptr");
        assert_contains(&line, "text_length_2=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        let mut input_w = wide("SELECT 1");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSqlW(
                dbc,
                input_w.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                out_w.as_mut_ptr(),
                out_w.len() as SQLINTEGER,
                &mut int_out,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "out_statement_text=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        // SQLRowCount / SQLNumResultCols / SQLNumParams / SQLDescribeParam
        traced.reset_trace();
        // SAFETY: `len_out` is writable and `stmt` is live.
        let rc = unsafe { SQLRowCount(stmt, &mut len_out) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=ptr");

        traced.reset_trace();
        // SAFETY: `small` is writable and `stmt` is live.
        let rc = unsafe { SQLNumResultCols(stmt, &mut small) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_count=ptr");

        traced.reset_trace();
        // SAFETY: `small` is writable and `stmt` is live.
        let rc = unsafe { SQLNumParams(stmt, &mut small) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "parameter_count=ptr");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeParam(
                stmt,
                1,
                &mut data_type,
                &mut ulen_out,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "data_type=ptr");
        assert_contains(&line, "parameter_size=ptr");
        assert_contains(&line, "decimal_digits=ptr");
        assert_contains(&line, "nullable=ptr");
    }

    #[test]
    fn sql_set_desc_field_logs_rec_field_value_and_length_without_dereference() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let desc = traced.desc(dbc);
        let ipd = handles::get_stmt(StmtId::from(
            handles::from_handle(stmt).expect("stmt token"),
        ))
        .expect("stmt")
        .implicit_descriptor_handle(SQL_ATTR_IMP_PARAM_DESC)
        .expect("ipd");
        let ipd = handles::to_handle(ipd);
        let mut value = ansi("DESC_FIELD_SENTINEL");
        traced.reset_trace();
        // SAFETY: `value` is valid and `ipd` is live.
        let rc = unsafe {
            SQLSetDescField(
                ipd,
                1,
                SQL_DESC_NAME as SQLSMALLINT,
                value.as_mut_ptr().cast(),
                value.len() as SQLINTEGER,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            &format!(
                "rec=1 field={} value=ptr length={}",
                SQL_DESC_NAME,
                value.len()
            ),
        );
        assert_not_contains(&line, "DESC_FIELD_SENTINEL");

        let mut value_w = wide("DESC_FIELD_SENTINEL");
        traced.reset_trace();
        // SAFETY: `value_w` is valid and `ipd` is live.
        let rc = unsafe {
            SQLSetDescFieldW(
                ipd,
                1,
                SQL_DESC_NAME as SQLSMALLINT,
                value_w.as_mut_ptr().cast(),
                (value_w.len() * 2) as SQLINTEGER,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            &format!(
                "rec=1 field={} value=ptr length={}",
                SQL_DESC_NAME,
                value_w.len() * 2
            ),
        );
        assert_not_contains(&line, "DESC_FIELD_SENTINEL");

        // A numeric field value is logged as ptr, not dereferenced.
        traced.reset_trace();
        // SAFETY: `desc` is live.
        let rc =
            unsafe { SQLSetDescField(desc, 0, SQL_DESC_COUNT as SQLSMALLINT, 1 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            &format!("rec=0 field={} value=ptr length=0", SQL_DESC_COUNT),
        );
    }

    #[test]
    fn sql_set_pos_logs_only_the_four_numeric_arguments() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLSetPos(stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLSetPos handle=stmt:");
        assert_contains(&line, "args=[row_number=1 operation=0 lock_type=0]");
    }

    #[test]
    fn diagnostic_text_is_never_logged_only_the_sqlstate() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
        let dbc_obj = handles::get_dbc(dbc_id).expect("dbc");
        dbc_obj
            .diags()
            .set(SqlState::GeneralError, 0, "DIAG_MESSAGE_SENTINEL");
        let mut state = ansi("STATE_SENTINEL");
        let mut message = ansi("MSG_SENTINEL");
        message.resize(64, 0);
        let mut native: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;
        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=HY000");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");
        assert_not_contains(&line, "MSG_SENTINEL");

        traced.reset_trace();
        // SAFETY: `message` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                message.as_mut_ptr().cast(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=HY000");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        // A clearing call logs its own record's SQLSTATE, not the message.
        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=-");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");
    }

    #[test]
    fn statement_text_is_logged_as_supplied_bounded_and_escaped() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut text = ansi("SELECT 'DDL_PASSWORD_SENTINEL'\n\t\"");
        traced.reset_trace();
        // SAFETY: `text` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirect(stmt, text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "statement_text=\"SELECT 'DDL_PASSWORD_SENTINEL'\\n\\t\\\"\"",
        );

        let long = "A".repeat(600);
        let mut long_text = ansi(&long);
        traced.reset_trace();
        // SAFETY: `long_text` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirect(stmt, long_text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "...");
        assert_not_contains(&line, &long);

        let mut text_w = wide("SELECT 'DDL_PASSWORD_SENTINEL'\n\t\"");
        traced.reset_trace();
        // SAFETY: `text_w` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirectW(stmt, text_w.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "statement_text=\"SELECT 'DDL_PASSWORD_SENTINEL'\\n\\t\\\"\"",
        );

        let mut prepare_text = ansi("SELECT 'PREPARE_SENTINEL'");
        traced.reset_trace();
        // SAFETY: `prepare_text` is valid and `stmt` is live.
        let rc = unsafe { SQLPrepare(stmt, prepare_text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "statement_text=\"SELECT 'PREPARE_SENTINEL'\"");

        let mut prepare_text_w = wide("SELECT 'PREPARE_SENTINEL'");
        traced.reset_trace();
        // SAFETY: `prepare_text_w` is valid and `stmt` is live.
        let rc =
            unsafe { SQLPrepareW(stmt, prepare_text_w.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "statement_text=\"SELECT 'PREPARE_SENTINEL'\"");

        let mut native_input = ansi("SELECT 'NATIVE_SENTINEL'");
        traced.reset_trace();
        // SAFETY: `native_input` is valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSql(
                dbc,
                native_input.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "in_statement_text=\"SELECT 'NATIVE_SENTINEL'\"");

        let mut native_input_w = wide("SELECT 'NATIVE_SENTINEL'");
        traced.reset_trace();
        // SAFETY: `native_input_w` is valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSqlW(
                dbc,
                native_input_w.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "in_statement_text=\"SELECT 'NATIVE_SENTINEL'\"");
    }

    #[test]
    fn non_secret_strings_are_logged_bounded_and_escaped() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);

        // DSN and user name.
        let mut server = ansi("DSN_SENTINEL\n\t\"");
        let mut user = ansi("USER_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLConnect(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "server_name=\"DSN_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "user_name=\"USER_SENTINEL\\n\\t\\\"\"");

        // Cursor name, ANSI and wide.
        let mut cursor = ansi("CURSOR_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: `cursor` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorName(stmt, cursor.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=\"CURSOR_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "name_length=-3");

        let mut cursor_w = wide("CURSOR_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: `cursor_w` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorNameW(stmt, cursor_w.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=\"CURSOR_SENTINEL\\n\\t\\\"\"");

        // Catalog filters: escaped, null, and invalid length.
        let mut catalog = ansi("CAT_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: `catalog` is valid and `stmt` is live.
        let rc = unsafe {
            SQLTables(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "catalog_name=\"CAT_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "schema_name=null");
        assert_contains(&line, "table_name=null");
        assert_contains(&line, "table_type=null");

        traced.reset_trace();
        // SAFETY: `catalog` is valid and `stmt` is live.
        let rc = unsafe {
            SQLTables(
                stmt,
                catalog.as_mut_ptr(),
                -2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "catalog_name=invalid-length");

        // SQL_ATTR_CURRENT_CATALOG input string, ANSI and wide.
        let mut catalog_attr = ansi("CATALOG_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: `catalog_attr` is valid and `dbc` is live.
        let rc = unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_attr.as_mut_ptr().cast(),
                SQLINTEGER::from(SQL_NTS),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=\"CATALOG_SENTINEL\\n\\t\\\"\"");

        let mut catalog_attr_w = wide("CATALOG_SENTINEL\n\t\"");
        traced.reset_trace();
        // SAFETY: `catalog_attr_w` is valid and `dbc` is live.
        let rc = unsafe {
            SQLSetConnectAttrW(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_attr_w.as_mut_ptr().cast(),
                SQLINTEGER::from(SQL_NTS),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=\"CATALOG_SENTINEL\\n\\t\\\"\"");

        // A long non-secret string is bounded with `...`.
        let long = "B".repeat(600);
        let mut long_cursor = ansi(&long);
        traced.reset_trace();
        // SAFETY: `long_cursor` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorName(stmt, long_cursor.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "...");
        assert_not_contains(&line, &long);
    }

    #[test]
    fn sql_set_env_attr_logs_attr_and_decimal_value() {
        let traced = Traced::new();
        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe {
            SQLSetEnvAttr(
                traced.env(),
                SQL_ATTR_ODBC_VERSION,
                SQL_OV_ODBC3 as SQLPOINTER,
                0,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=200 value=3");
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");

        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe { SQLSetEnvAttr(traced.env(), SQL_ATTR_OUTPUT_NTS, 1 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=10001 value=1");

        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe { SQLSetEnvAttr(traced.env(), SQL_ATTR_CP_MATCH, 0 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=202 value=0");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HYC00");
    }

    #[test]
    fn sql_set_connect_attr_logs_integer_catalog_text_or_pointer() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();

        // Host-owned integer attribute.
        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=103 value=30");

        // SQL_ATTR_CURRENT_CATALOG logs the validated string.
        let mut catalog = ansi("CATALOG_SENTINEL");
        traced.reset_trace();
        // SAFETY: `catalog` is valid and `dbc` is live.
        let rc = unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                SQLINTEGER::from(SQL_NTS),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=\"CATALOG_SENTINEL\"");

        let mut catalog_w = wide("CATALOG_SENTINEL");
        traced.reset_trace();
        // SAFETY: `catalog_w` is valid and `dbc` is live.
        let rc = unsafe {
            SQLSetConnectAttrW(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_w.as_mut_ptr().cast(),
                SQLINTEGER::from(SQL_NTS),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=\"CATALOG_SENTINEL\"");

        // Every other attribute logs a pointer and length without dereference.
        let mut sentinel = ansi("POINTEE_SENTINEL");
        traced.reset_trace();
        // SAFETY: `sentinel` is valid and `dbc` is live.
        let rc =
            unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_QUIET_MODE, sentinel.as_mut_ptr().cast(), 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=111 value=ptr length=0");
        assert_not_contains(&line, "POINTEE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_QUIET_MODE, std::ptr::null_mut(), 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=111 value=null length=0");
    }

    #[test]
    fn sql_set_stmt_attr_logs_integer_or_pointer() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_MAX_ROWS, 5 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=1 value=5");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLSetStmtAttrW(stmt, SQL_ATTR_MAX_ROWS, 7 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=1 value=7");

        let mut sentinel = ansi("POINTEE_SENTINEL");
        traced.reset_trace();
        // SAFETY: `sentinel` is valid and `stmt` is live.
        let rc = unsafe {
            SQLSetStmtAttr(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                sentinel.as_mut_ptr().cast(),
                0,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=25 value=ptr length=0");
        assert_not_contains(&line, "POINTEE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut(), 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=25 value=null length=0");
    }

    #[test]
    fn sql_get_connect_attr_logs_output_pointer_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut length: SQLINTEGER = 0;

        traced.reset_trace();
        // SAFETY: `out` and `length` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                out.as_mut_ptr().cast(),
                out.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_contains(&line, "sqlstate=08S01");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        let mut out_w = wide("OUTPUT_SENTINEL");
        traced.reset_trace();
        // SAFETY: `out_w` and `length` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttrW(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                out_w.as_mut_ptr().cast(),
                (out_w.len() * 2) as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=ptr");
        assert_contains(&line, "sqlstate=08S01");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=1209 value=null length=0 string_length=null");
    }

    #[test]
    fn sql_get_stmt_attr_and_get_env_attr_log_output_pointers_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut ulen: SQLULEN = 0;
        let mut int_out: SQLINTEGER = 0;
        let mut length: SQLINTEGER = 0;

        traced.reset_trace();
        // SAFETY: `ulen` and `length` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut ulen as *mut SQLULEN).cast(),
                0,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=1 value=ptr length=0 string_length=ptr");

        traced.reset_trace();
        // SAFETY: `ulen` and `length` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetStmtAttrW(
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut ulen as *mut SQLULEN).cast(),
                0,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=1 value=ptr length=0 string_length=ptr");

        traced.reset_trace();
        // SAFETY: `int_out` and `length` are writable and the env is live.
        let rc = unsafe {
            SQLGetEnvAttr(
                traced.env(),
                SQL_ATTR_ODBC_VERSION,
                (&mut int_out as *mut SQLINTEGER).cast(),
                4,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=200 value=ptr length=4 string_length=ptr");

        traced.reset_trace();
        // SAFETY: the env is live.
        let rc = unsafe {
            SQLGetEnvAttr(
                traced.env(),
                SQL_ATTR_ODBC_VERSION,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "attr=200 value=null length=0 string_length=null");

        // A sentinel in the output buffer is never read.
        let mut sentinel_out = ansi("OUTPUT_SENTINEL");
        traced.reset_trace();
        // SAFETY: `sentinel_out` and `length` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                sentinel_out.as_mut_ptr().cast(),
                sentinel_out.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_not_contains(&line, "OUTPUT_SENTINEL");
    }

    #[test]
    fn sql_get_info_and_get_functions_log_output_pointers_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut out_w = wide("OUTPUT_SENTINEL");
        let mut small: SQLSMALLINT = 0;
        let mut supported: SQLUSMALLINT = 0;

        traced.reset_trace();
        // SAFETY: `out` and `small` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetInfo(
                dbc,
                SQL_DRIVER_NAME,
                out.as_mut_ptr().cast(),
                out.len() as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "info_type=6 info_value=ptr");
        assert_contains(&line, "string_length=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `out_w` and `small` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetInfoW(
                dbc,
                SQL_DRIVER_NAME,
                out_w.as_mut_ptr().cast(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "info_type=6 info_value=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `supported` is writable and `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, &mut supported) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "supported_ptr=ptr");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "supported_ptr=null");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe {
            SQLGetInfo(
                dbc,
                SQL_DRIVER_NAME,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "info_value=null");
        assert_contains(&line, "string_length=null");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_get_diag_rec_and_field_log_output_pointers_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
        let dbc_obj = handles::get_dbc(dbc_id).expect("dbc");
        dbc_obj
            .diags()
            .set(SqlState::GeneralError, 0, "DIAG_MESSAGE_SENTINEL");
        let mut state = ansi("STATE_SENTINEL");
        let mut state_w = wide("STATE_SENTINEL");
        let mut message = ansi("MSG_SENTINEL");
        message.resize(64, 0);
        let mut message_w = wide("MSG_SENTINEL");
        message_w.resize(64, 0);
        let mut native: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;

        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "handle_type=2 rec_number=1 sql_state=ptr native_error=ptr message_text=ptr",
        );
        assert_contains(&line, "text_length=ptr");
        assert_contains(&line, "sqlstate=HY000");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRecW(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state_w.as_mut_ptr(),
                &mut native,
                message_w.as_mut_ptr(),
                (message_w.len() * 2) as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "message_text=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `message` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                message.as_mut_ptr().cast(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "handle_type=2 rec_number=1 diag_identifier=6 diag_info=ptr",
        );
        assert_contains(&line, "string_length=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `message_w` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                message_w.as_mut_ptr().cast(),
                (message_w.len() * 2) as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "diag_info=ptr");
        assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sql_state=null native_error=null message_text=null");
        assert_contains(&line, "text_length=null");

        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "diag_info=null");
        assert_contains(&line, "string_length=null");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_describe_and_fetch_log_output_pointers_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut out_w = wide("OUTPUT_SENTINEL");
        let mut name_len: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        let mut string_length: SQLSMALLINT = 0;
        let mut numeric_attribute: SQLLEN = 0;
        let mut length_or_indicator: SQLLEN = 0;
        let mut row_count: SQLLEN = 0;
        let mut column_count: SQLSMALLINT = 0;
        let mut parameter_count: SQLSMALLINT = 0;
        let mut parameter_size: SQLULEN = 0;
        let mut rows_fetched: SQLULEN = 0;
        let mut row_status: [SQLUSMALLINT; 1] = [0];

        // SQLDescribeCol / SQLDescribeColW
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeCol(
                stmt,
                1,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_number=1 column_name=ptr");
        assert_contains(
            &line,
            "name_length=ptr data_type=ptr column_size=ptr decimal_digits=ptr nullable=ptr",
        );
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeColW(
                stmt,
                1,
                out_w.as_mut_ptr(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLDescribeCol(
                stmt,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "column_name=null buffer_length=0 name_length=null data_type=null column_size=null decimal_digits=null nullable=null",
        );

        // SQLColAttribute / SQLColAttributeW
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_NAME,
                out.as_mut_ptr().cast(),
                out.len() as SQLSMALLINT,
                &mut string_length,
                &mut numeric_attribute,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_number=1 field=1011 character_attribute=ptr");
        assert_contains(&line, "string_length=ptr numeric_attribute=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLColAttributeW(
                stmt,
                1,
                SQL_DESC_NAME,
                out_w.as_mut_ptr().cast(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut string_length,
                &mut numeric_attribute,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "character_attribute=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "character_attribute=null buffer_length=0 string_length=null numeric_attribute=null",
        );

        // SQLGetData
        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                out.as_mut_ptr().cast(),
                out.len() as SQLLEN,
                &mut length_or_indicator,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_number=1 target_type=1 target_value=ptr");
        assert_contains(&line, "length_or_indicator=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "target_value=null buffer_length=0 length_or_indicator=null",
        );

        // SQLFetch / SQLFetchScroll / SQLExtendedFetch
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFetch(stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLFetch handle=stmt:");
        assert_contains(&line, "args=[]");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFetchScroll(stmt, SQL_FETCH_NEXT, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "fetch_orientation=1 fetch_offset=0");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLExtendedFetch(
                stmt,
                SQL_FETCH_NEXT as SQLUSMALLINT,
                0,
                &mut rows_fetched,
                row_status.as_mut_ptr(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=ptr row_status_array=ptr");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLExtendedFetch(
                stmt,
                SQL_FETCH_NEXT as SQLUSMALLINT,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=null row_status_array=null");

        // SQLRowCount / SQLNumResultCols / SQLNumParams / SQLDescribeParam
        traced.reset_trace();
        // SAFETY: `row_count` is writable and `stmt` is live.
        let rc = unsafe { SQLRowCount(stmt, &mut row_count) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=ptr");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLRowCount(stmt, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "row_count=null");

        traced.reset_trace();
        // SAFETY: `column_count` is writable and `stmt` is live.
        let rc = unsafe { SQLNumResultCols(stmt, &mut column_count) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_count=ptr");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLNumResultCols(stmt, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "column_count=null");

        traced.reset_trace();
        // SAFETY: `parameter_count` is writable and `stmt` is live.
        let rc = unsafe { SQLNumParams(stmt, &mut parameter_count) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "parameter_count=ptr");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLNumParams(stmt, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "parameter_count=null");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `stmt` is live.
        let rc = unsafe {
            SQLDescribeParam(
                stmt,
                1,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "parameter_number=1 data_type=ptr parameter_size=ptr decimal_digits=ptr nullable=ptr",
        );

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLDescribeParam(
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "data_type=null parameter_size=null decimal_digits=null nullable=null",
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_get_desc_field_and_rec_log_output_pointers_only() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let desc = traced.desc(dbc);
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut out_w = wide("OUTPUT_SENTINEL");
        let mut int_out: SQLINTEGER = 0;
        let mut length: SQLINTEGER = 0;
        let mut name_len: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut sub_type: SQLSMALLINT = 0;
        let mut rec_length: SQLLEN = 0;
        let mut precision: SQLSMALLINT = 0;
        let mut scale: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;

        traced.reset_trace();
        // SAFETY: `int_out` and `length` are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescField(
                desc,
                0,
                SQL_DESC_COUNT as SQLSMALLINT,
                (&mut int_out as *mut SQLINTEGER).cast(),
                0,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "rec=0 field=1001 value=ptr length=0 string_length=ptr",
        );

        traced.reset_trace();
        // SAFETY: `int_out` and `length` are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescFieldW(
                desc,
                0,
                SQL_DESC_COUNT as SQLSMALLINT,
                (&mut int_out as *mut SQLINTEGER).cast(),
                0,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "rec=0 field=1001 value=ptr length=0 string_length=ptr",
        );

        traced.reset_trace();
        // SAFETY: `desc` is live.
        let rc = unsafe {
            SQLGetDescField(
                desc,
                0,
                SQL_DESC_COUNT as SQLSMALLINT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "value=null length=0 string_length=null");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescRec(
                desc,
                1,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut sub_type,
                &mut rec_length,
                &mut precision,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(&line, "rec=1 name=ptr");
        assert_contains(
            &line,
            "string_length=ptr type=ptr sub_type=ptr length=ptr precision=ptr scale=ptr nullable=ptr",
        );
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: output buffers are writable and `desc` is live.
        let rc = unsafe {
            SQLGetDescRecW(
                desc,
                1,
                out_w.as_mut_ptr(),
                (out_w.len() * 2) as SQLSMALLINT,
                &mut name_len,
                &mut data_type,
                &mut sub_type,
                &mut rec_length,
                &mut precision,
                &mut scale,
                &mut nullable,
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(&line, "name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `desc` is live.
        let rc = unsafe {
            SQLGetDescRec(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(
            &line,
            "name=null buffer_length=0 string_length=null type=null sub_type=null length=null precision=null scale=null nullable=null",
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_catalog_functions_log_filters_bounded_and_escaped() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut catalog = ansi("CAT_SENTINEL\n\t\"");
        let mut schema = ansi("SCHEMA_SENTINEL\n\t\"");
        let mut table = ansi("TABLE_SENTINEL\n\t\"");
        let mut column = ansi("COLUMN_SENTINEL\n\t\"");
        let mut table_type = ansi("TABLE_TYPE_SENTINEL\n\t\"");
        let mut procedure = ansi("PROC_SENTINEL\n\t\"");
        let mut catalog_w = wide("CAT_SENTINEL\n\t\"");
        let mut schema_w = wide("SCHEMA_SENTINEL\n\t\"");
        let mut table_w = wide("TABLE_SENTINEL\n\t\"");
        let mut column_w = wide("COLUMN_SENTINEL\n\t\"");
        let mut table_type_w = wide("TABLE_TYPE_SENTINEL\n\t\"");
        let mut procedure_w = wide("PROC_SENTINEL\n\t\"");

        // SQLTables / SQLTablesW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLTables(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                table_type.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLTables handle=stmt:");
        assert_contains(&line, "catalog_name=\"CAT_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "schema_name=\"SCHEMA_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "table_name=\"TABLE_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "table_type=\"TABLE_TYPE_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLTablesW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                table_type_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLTablesW handle=stmt:");
        assert_contains(&line, "catalog_name=\"CAT_SENTINEL\\n\\t\\\"\"");

        // SQLColumns / SQLColumnsW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLColumns(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                column.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLColumns handle=stmt:");
        assert_contains(&line, "column_name=\"COLUMN_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLColumnsW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                column_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLColumnsW handle=stmt:");
        assert_contains(&line, "column_name=\"COLUMN_SENTINEL\\n\\t\\\"\"");

        // SQLPrimaryKeys / SQLPrimaryKeysW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLPrimaryKeys(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLPrimaryKeys handle=stmt:");
        assert_contains(&line, "table_name=\"TABLE_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLPrimaryKeysW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLPrimaryKeysW handle=stmt:");

        // SQLForeignKeys / SQLForeignKeysW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLForeignKeys(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLForeignKeys handle=stmt:");
        assert_contains(&line, "pk_catalog_name=\"CAT_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "fk_table_name=\"TABLE_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLForeignKeysW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLForeignKeysW handle=stmt:");

        // SQLStatistics / SQLStatisticsW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLStatistics(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                1,
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLStatistics handle=stmt:");
        assert_contains(&line, "table_name=\"TABLE_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLStatisticsW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                1,
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLStatisticsW handle=stmt:");

        // SQLSpecialColumns / SQLSpecialColumnsW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLSpecialColumns(
                stmt,
                SQL_BEST_ROWID,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                0,
                SQL_NULLABLE,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLSpecialColumns handle=stmt:");
        assert_contains(&line, "catalog_name=\"CAT_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLSpecialColumnsW(
                stmt,
                SQL_BEST_ROWID,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                0,
                SQL_NULLABLE,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLSpecialColumnsW handle=stmt:");

        // SQLProcedures / SQLProceduresW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLProcedures(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                procedure.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLProcedures handle=stmt:");
        assert_contains(&line, "procedure_name=\"PROC_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLProceduresW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                procedure_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLProceduresW handle=stmt:");

        // SQLProcedureColumns / SQLProcedureColumnsW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLProcedureColumns(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                procedure.as_mut_ptr(),
                SQL_NTS,
                column.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLProcedureColumns handle=stmt:");
        assert_contains(&line, "procedure_name=\"PROC_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "column_name=\"COLUMN_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLProcedureColumnsW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                procedure_w.as_mut_ptr(),
                SQL_NTS,
                column_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLProcedureColumnsW handle=stmt:");

        // SQLTablePrivileges / SQLTablePrivilegesW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLTablePrivileges(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLTablePrivileges handle=stmt:");
        assert_contains(&line, "table_name=\"TABLE_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLTablePrivilegesW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLTablePrivilegesW handle=stmt:");

        // SQLColumnPrivileges / SQLColumnPrivilegesW
        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLColumnPrivileges(
                stmt,
                catalog.as_mut_ptr(),
                SQL_NTS,
                schema.as_mut_ptr(),
                SQL_NTS,
                table.as_mut_ptr(),
                SQL_NTS,
                column.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLColumnPrivileges handle=stmt:");
        assert_contains(&line, "column_name=\"COLUMN_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLColumnPrivilegesW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                schema_w.as_mut_ptr(),
                SQL_NTS,
                table_w.as_mut_ptr(),
                SQL_NTS,
                column_w.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLColumnPrivilegesW handle=stmt:");

        // Null filter and invalid length.
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLTables(
                stmt,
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
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "catalog_name=null schema_name=null table_name=null table_type=null",
        );

        traced.reset_trace();
        // SAFETY: `catalog` is valid and `stmt` is live.
        let rc = unsafe {
            SQLTables(
                stmt,
                catalog.as_mut_ptr(),
                -2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "catalog_name=invalid-length");
    }

    #[test]
    fn sql_set_cursor_name_and_get_cursor_name_log_strings_or_output_pointer() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut cursor = ansi("CURSOR_SENTINEL\n\t\"");
        let mut cursor_w = wide("CURSOR_SENTINEL\n\t\"");
        let mut out = ansi("OUTPUT_SENTINEL");
        out.resize(64, 0);
        let mut out_w = wide("OUTPUT_SENTINEL");
        out_w.resize(64, 0);
        let mut name_length: SQLSMALLINT = 0;

        traced.reset_trace();
        // SAFETY: `cursor` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorName(stmt, cursor.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=\"CURSOR_SENTINEL\\n\\t\\\"\"");
        assert_contains(&line, "name_length=-3");

        traced.reset_trace();
        // SAFETY: `cursor_w` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorNameW(stmt, cursor_w.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=\"CURSOR_SENTINEL\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: `out` and `name_length` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetCursorName(
                stmt,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut name_length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=ptr");
        assert_contains(&line, "name_length=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `out_w` and `name_length` are writable and `stmt` is live.
        let rc = unsafe {
            SQLGetCursorNameW(
                stmt,
                out_w.as_mut_ptr(),
                out_w.len() as SQLSMALLINT,
                &mut name_length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLGetCursorName(stmt, std::ptr::null_mut(), 0, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=null buffer_length=0 name_length=null");
    }

    #[test]
    fn sql_native_sql_logs_input_text_and_output_pointer() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let mut input = ansi("SELECT 'NATIVE_SENTINEL'\n\t\"");
        let mut input_w = wide("SELECT 'NATIVE_SENTINEL'\n\t\"");
        let mut out = ansi("OUTPUT_SENTINEL");
        out.resize(128, 0);
        let mut out_w = wide("OUTPUT_SENTINEL");
        out_w.resize(128, 0);
        let mut text_length: SQLINTEGER = 0;

        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSql(
                dbc,
                input.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                out.as_mut_ptr(),
                out.len() as SQLINTEGER,
                &mut text_length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "in_statement_text=\"SELECT 'NATIVE_SENTINEL'\\n\\t\\\"\"",
        );
        assert_contains(&line, "out_statement_text=ptr");
        assert_contains(&line, "text_length_2=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSqlW(
                dbc,
                input_w.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                out_w.as_mut_ptr(),
                out_w.len() as SQLINTEGER,
                &mut text_length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "in_statement_text=\"SELECT 'NATIVE_SENTINEL'\\n\\t\\\"\"",
        );
        assert_contains(&line, "out_statement_text=ptr");
        assert_not_contains(&line, "OUTPUT_SENTINEL");

        traced.reset_trace();
        // SAFETY: `input` is valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSql(
                dbc,
                input.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "out_statement_text=null");
        assert_contains(&line, "text_length_2=null");
    }

    #[test]
    fn sql_bind_col_and_set_desc_rec_log_pointers_and_numeric_args() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let desc = traced.desc(dbc);
        let mut target = ansi("TARGET_SENTINEL");
        let mut data = ansi("DATA_SENTINEL");
        let mut indicator: SQLLEN = 0;
        let mut string_length: SQLLEN = 0;

        traced.reset_trace();
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                target.as_mut_ptr().cast(),
                target.len() as SQLLEN,
                &mut indicator,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            &format!(
                "column_number=1 target_type=1 target_value=ptr buffer_length={} length_or_indicator=ptr",
                target.len()
            ),
        );
        assert_not_contains(&line, "TARGET_SENTINEL");

        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "target_value=null buffer_length=0 length_or_indicator=null",
        );

        traced.reset_trace();
        // SAFETY: pointers are valid and `desc` is live.
        let rc = unsafe {
            SQLSetDescRec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                10,
                0,
                0,
                data.as_mut_ptr().cast(),
                &mut string_length,
                &mut indicator,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(
            &line,
            "rec=1 type=1 sub_type=0 length=10 precision=0 scale=0 data=ptr string_length=ptr indicator=ptr",
        );
        assert_not_contains(&line, "DATA_SENTINEL");

        traced.reset_trace();
        // SAFETY: `desc` is live.
        let rc = unsafe {
            SQLSetDescRec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                10,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "data=null string_length=null indicator=null");
    }

    #[test]
    fn sql_copy_desc_logs_source_and_target_handles() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let source = traced.desc(dbc);
        let target = traced.desc(dbc);
        let source_token = handles::from_handle(source).expect("source token");
        let target_token = handles::from_handle(target).expect("target token");

        traced.reset_trace();
        // SAFETY: both descriptors are live.
        let rc = unsafe { SQLCopyDesc(source, target) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, &format!("SQLCopyDesc handle=desc:{target_token}"));
        assert_contains(
            &line,
            &format!("source=desc:{source_token} target=desc:{target_token}"),
        );
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");

        // The diagnostic handle is the target descriptor: an unprepared IRD
        // source posts HY007 on the target.
        let ird = handles::get_stmt(StmtId::from(
            handles::from_handle(stmt).expect("stmt token"),
        ))
        .expect("stmt")
        .implicit_descriptor_handle(SQL_ATTR_IMP_ROW_DESC)
        .expect("ird");
        let ird = handles::to_handle(ird);
        traced.reset_trace();
        // SAFETY: `ird` and `target` are live.
        let rc = unsafe { SQLCopyDesc(ird, target) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, &format!("SQLCopyDesc handle=desc:{target_token}"));
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY007");

        // A null source is traced on a live target with SQL_INVALID_HANDLE.
        let fresh_target = traced.desc(dbc);
        let fresh_token = handles::from_handle(fresh_target).expect("fresh token");
        traced.reset_trace();
        // SAFETY: `fresh_target` is live.
        let rc = unsafe { SQLCopyDesc(std::ptr::null_mut(), fresh_target) };
        assert_eq!(rc, SQL_INVALID_HANDLE);
        let line = traced.last_line();
        assert_contains(&line, "source=desc:null");
        assert_contains(&line, &format!("target=desc:{fresh_token}"));
        assert_contains(&line, "rc=SQL_INVALID_HANDLE sqlstate=-");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_wide_entrypoints_log_decoded_utf16le_strings() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let ipd = handles::get_stmt(StmtId::from(
            handles::from_handle(stmt).expect("stmt token"),
        ))
        .expect("stmt")
        .implicit_descriptor_handle(SQL_ATTR_IMP_PARAM_DESC)
        .expect("ipd");
        let ipd = handles::to_handle(ipd);

        // SQLConnectW
        let mut server = wide("DSN_CAFÉ\n\t\"");
        let mut user = wide("USER_CAFÉ\n\t\"");
        traced.reset_trace();
        // SAFETY: pointers are valid and `dbc` is live.
        let rc = unsafe {
            SQLConnectW(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "server_name=\"DSN_CAFÉ\\n\\t\\\"\"");
        assert_contains(&line, "user_name=\"USER_CAFÉ\\n\\t\\\"\"");

        // SQLDriverConnectW
        let mut conn = wide("DSN=DSN_CAFÉ;UID=u;PWD=secret-sentinel;DATABASE=db");
        traced.reset_trace();
        // SAFETY: `conn` is valid and `dbc` is live.
        let rc = unsafe {
            SQLDriverConnectW(
                dbc,
                std::ptr::null_mut(),
                conn.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                SQL_DRIVER_NOPROMPT,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(
            &line,
            "in_connection_string=\"DSN=DSN_CAFÉ;UID=u;PWD=***;DATABASE=db\"",
        );
        assert_not_contains(&line, "secret-sentinel");

        // SQLExecDirectW / SQLPrepareW
        let mut text = wide("SELECT 'CAFÉ'\n\t\"");
        traced.reset_trace();
        // SAFETY: `text` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirectW(stmt, text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "statement_text=\"SELECT 'CAFÉ'\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: `text` is valid and `stmt` is live.
        let rc = unsafe { SQLPrepareW(stmt, text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "statement_text=\"SELECT 'CAFÉ'\\n\\t\\\"\"");

        // SQLNativeSqlW
        traced.reset_trace();
        // SAFETY: `text` is valid and `dbc` is live.
        let rc = unsafe {
            SQLNativeSqlW(
                dbc,
                text.as_mut_ptr(),
                SQLINTEGER::from(SQL_NTS),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "in_statement_text=\"SELECT 'CAFÉ'\\n\\t\\\"\"");

        // SQLSetCursorNameW
        let mut cursor = wide("CURSOR_CAFÉ\n\t\"");
        traced.reset_trace();
        // SAFETY: `cursor` is valid and `stmt` is live.
        let rc = unsafe { SQLSetCursorNameW(stmt, cursor.as_mut_ptr(), SQL_NTS) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "cursor_name=\"CURSOR_CAFÉ\\n\\t\\\"\"");

        // SQLSetConnectAttrW
        let mut catalog = wide("CATALOG_CAFÉ\n\t\"");
        traced.reset_trace();
        // SAFETY: `catalog` is valid and `dbc` is live.
        let rc = unsafe {
            SQLSetConnectAttrW(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                SQLINTEGER::from(SQL_NTS),
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "attr=109 value=\"CATALOG_CAFÉ\\n\\t\\\"\"");

        // SQLSetStmtAttrW (no string argument; traced without panic)
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLSetStmtAttrW(stmt, SQL_ATTR_MAX_ROWS, 3 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLSetStmtAttrW handle=stmt:");
        assert_contains(&line, "attr=1 value=3");

        // SQLSetDescFieldW (pointer-only; traced without panic)
        let mut desc_value = wide("DESC_CAFÉ");
        traced.reset_trace();
        // SAFETY: `desc_value` is valid and `ipd` is live.
        let rc = unsafe {
            SQLSetDescFieldW(
                ipd,
                1,
                SQL_DESC_NAME as SQLSMALLINT,
                desc_value.as_mut_ptr().cast(),
                (desc_value.len() * 2) as SQLINTEGER,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLSetDescFieldW handle=desc:");
        assert_contains(&line, "value=ptr");

        // SQLTablesW / SQLColumnsW
        let mut catalog_w = wide("CAT_CAFÉ\n\t\"");
        traced.reset_trace();
        // SAFETY: `catalog_w` is valid and `stmt` is live.
        let rc = unsafe {
            SQLTablesW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "catalog_name=\"CAT_CAFÉ\\n\\t\\\"\"");

        traced.reset_trace();
        // SAFETY: `catalog_w` is valid and `stmt` is live.
        let rc = unsafe {
            SQLColumnsW(
                stmt,
                catalog_w.as_mut_ptr(),
                SQL_NTS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "catalog_name=\"CAT_CAFÉ\\n\\t\\\"\"");

        // A lone surrogate is handled without panic.
        let mut lone: Vec<SQLWCHAR> = vec![0xD800, 0x0041, 0];
        traced.reset_trace();
        // SAFETY: `lone` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirectW(stmt, lone.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLExecDirectW handle=stmt:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=22018");
    }

    #[test]
    fn return_code_and_sqlstate_are_logged_for_success_warning_error_no_data_need_data() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);

        // SQL_SUCCESS with no record.
        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");

        // SQL_SUCCESS_WITH_INFO / 01004.
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut small: SQLSMALLINT = 0;
        traced.reset_trace();
        // SAFETY: `out` and `small` are writable and `dbc` is live.
        let rc =
            unsafe { SQLGetInfo(dbc, SQL_DRIVER_NAME, out.as_mut_ptr().cast(), 2, &mut small) };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_SUCCESS_WITH_INFO sqlstate=01004");

        // Host-local error.
        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe { SQLSetEnvAttr(traced.env(), SQL_ATTR_ODBC_VERSION, 99 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY024");

        // SQL_NO_DATA.
        let fresh_dbc = traced.dbc();
        traced.reset_trace();
        // SAFETY: `fresh_dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                fresh_dbc,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, SQL_NO_DATA);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_NO_DATA sqlstate=-");

        // SQL_NEED_DATA.
        let mut value = ansi("VALUE_SENTINEL");
        let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
        // SAFETY: pointers are valid and `stmt` is live.
        let rc = unsafe {
            SQLBindParameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                value.as_mut_ptr().cast(),
                value.len() as SQLLEN,
                &mut indicator,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let mut text = ansi("INSERT INTO t VALUES (?)");
        traced.reset_trace();
        // SAFETY: `text` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirect(stmt, text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_NEED_DATA);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_NEED_DATA sqlstate=-");
        // End the need-data sequence so the statement can be freed.
        // SAFETY: `stmt` is live.
        let _ = unsafe { SQLCancel(stmt) };
    }

    #[test]
    fn diagnostic_handle_rules_for_alloc_copy_and_env() {
        let traced = Traced::new();
        let dbc = traced.dbc();
        let connected = traced.connected_dbc();
        let stmt = traced.stmt(connected);
        let target = traced.desc(connected);

        // SQLAllocHandle(STMT) on an unconnected DBC posts 08003 on the parent.
        traced.reset_trace();
        let mut new_stmt: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `new_stmt` is writable and `dbc` is live.
        let rc = unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc, &mut new_stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLAllocHandle handle=dbc:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=08003");

        // SQLAllocHandle(DESC) on an unconnected DBC posts 08003 on the parent.
        traced.reset_trace();
        let mut new_desc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `new_desc` is writable and `dbc` is live.
        let rc = unsafe { SQLAllocHandle(SQL_HANDLE_DESC, dbc, &mut new_desc) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLAllocHandle handle=dbc:");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=08003");

        // SQLAllocHandle(DBC) uses the environment's diagnostic sink.
        traced.reset_trace();
        let mut new_dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `new_dbc` is writable and the environment handle is live.
        let rc = unsafe { SQLAllocHandle(SQL_HANDLE_DBC, traced.env(), &mut new_dbc) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLAllocHandle handle=env:");
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");
        // SAFETY: `new_dbc` is live.
        let _ = unsafe { SQLFreeHandle(SQL_HANDLE_DBC, new_dbc) };

        // SQLAllocConnect uses the environment's diagnostic sink.
        traced.reset_trace();
        let mut new_dbc2: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `new_dbc2` is writable and the environment handle is live.
        let rc = unsafe { SQLAllocConnect(traced.env(), &mut new_dbc2) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLAllocConnect handle=env:");
        assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");
        // SAFETY: `new_dbc2` is live.
        let _ = unsafe { SQLFreeConnect(new_dbc2) };

        // SQLCopyDesc uses the target descriptor's diagnostic sink.
        let ird = handles::get_stmt(StmtId::from(
            handles::from_handle(stmt).expect("stmt token"),
        ))
        .expect("stmt")
        .implicit_descriptor_handle(SQL_ATTR_IMP_ROW_DESC)
        .expect("ird");
        let ird = handles::to_handle(ird);
        let target_token = handles::from_handle(target).expect("target token");
        traced.reset_trace();
        // SAFETY: `ird` and `target` are live.
        let rc = unsafe { SQLCopyDesc(ird, target) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, &format!("SQLCopyDesc handle=desc:{target_token}"));
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY007");

        // SQLAllocHandle(ENV) and SQLAllocEnv have no diagnostic handle.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let mut env: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env` is writable.
            assert_eq!(
                unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env) },
                SQL_SUCCESS
            );
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocHandle handle=none:null");
            assert_contains(&lines[0], "rc=SQL_SUCCESS sqlstate=-");
            // SAFETY: `env` is live.
            assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env) }, SQL_SUCCESS);
        }
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = temp.path().join("trace.log");
            let _key = traced_key(&path);
            let mut env: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `env` is writable.
            assert_eq!(unsafe { SQLAllocEnv(&mut env) }, SQL_SUCCESS);
            let lines = read_lines(&path);
            assert_eq!(lines.len(), 1);
            assert_contains(&lines[0], "SQLAllocEnv handle=none:null");
            assert_contains(&lines[0], "rc=SQL_SUCCESS sqlstate=-");
            // SAFETY: `env` is live.
            assert_eq!(unsafe { SQLFreeEnv(env) }, SQL_SUCCESS);
        }
    }

    #[test]
    fn non_clearing_calls_may_log_a_pre_existing_record() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let dbc_id = DbcId::from(handles::from_handle(dbc).expect("dbc token"));
        let dbc_obj = handles::get_dbc(dbc_id).expect("dbc");
        dbc_obj
            .diags()
            .set(SqlState::GeneralError, 0, "PRE_EXISTING_SENTINEL");
        let mut state = ansi("STATE_SENTINEL");
        let mut message = ansi("MSG_SENTINEL");
        message.resize(64, 0);
        let mut native: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;

        // SQLGetDiagRec does not clear diagnostics.
        traced.reset_trace();
        // SAFETY: output buffers are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=HY000");
        assert_not_contains(&line, "PRE_EXISTING_SENTINEL");

        // SQLGetDiagField does not clear diagnostics.
        traced.reset_trace();
        // SAFETY: `message` is writable and `dbc` is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc,
                1,
                6,
                message.as_mut_ptr().cast(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=HY000");

        // SQLCancelHandle does not clear diagnostics.
        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLCancelHandle(SQL_HANDLE_DBC, dbc) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=HY000");

        // A clearing call logs its own record or `-`.
        traced.reset_trace();
        // SAFETY: `dbc` is live.
        let rc = unsafe { SQLGetFunctions(dbc, SQL_API_SQLCONNECT, std::ptr::null_mut()) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "sqlstate=-");

        // Free calls do not clear diagnostics at entry.
        let free_dbc = traced.dbc();
        let free_id = DbcId::from(handles::from_handle(free_dbc).expect("dbc token"));
        handles::get_dbc(free_id).expect("dbc").diags().set(
            SqlState::GeneralError,
            0,
            "PRE_EXISTING_SENTINEL",
        );
        traced.reset_trace();
        // SAFETY: `free_dbc` is live.
        let rc = unsafe { SQLFreeConnect(free_dbc) };
        assert_eq!(rc, SQL_SUCCESS);
        let line = traced.last_line();
        assert_contains(&line, "SQLFreeConnect handle=dbc:");
        assert_contains(&line, "sqlstate=HY000");
    }

    #[test]
    fn host_local_validation_normalization_capability_and_state_errors_are_traced() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);

        // Host-local validation error HY009.
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLExecDirect(stmt, std::ptr::null_mut(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY009");

        // Host-local validation error HY024.
        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe { SQLSetEnvAttr(traced.env(), SQL_ATTR_ODBC_VERSION, 99 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY024");

        // Normalization error 22018 (a lone surrogate in wide statement text).
        let mut lone: Vec<SQLWCHAR> = vec![0xD800, 0];
        traced.reset_trace();
        // SAFETY: `lone` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirectW(stmt, lone.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=22018");

        // Capability gate HYC00.
        traced.reset_trace();
        // SAFETY: the environment handle is live.
        let rc = unsafe { SQLSetEnvAttr(traced.env(), SQL_ATTR_OUTPUT_NTS, 0 as SQLPOINTER, 0) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HYC00");

        // State error HY010.
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLFetch(stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=HY010");

        // State error 24000.
        traced.reset_trace();
        // SAFETY: `stmt` is live.
        let rc = unsafe { SQLCloseCursor(stmt) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=24000");

        // A forwarded call that fails is traced with the host's mapped SQLSTATE.
        let mut out = ansi("OUTPUT_SENTINEL");
        let mut small: SQLSMALLINT = 0;
        traced.reset_trace();
        // SAFETY: `out` and `small` are writable and `dbc` is live.
        let rc = unsafe {
            SQLGetInfo(
                dbc,
                SQL_DBMS_NAME,
                out.as_mut_ptr().cast(),
                out.len() as SQLSMALLINT,
                &mut small,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "rc=SQL_ERROR sqlstate=08S01");
    }

    #[test]
    fn trace_does_not_record_wire_frames_or_sidecar_internals() {
        let traced = Traced::new();
        let dbc = traced.connected_dbc();
        let stmt = traced.stmt(dbc);
        let mut text = ansi("SELECT 1");
        traced.reset_trace();
        // SAFETY: `text` is valid and `stmt` is live.
        let rc = unsafe { SQLExecDirect(stmt, text.as_mut_ptr(), SQLINTEGER::from(SQL_NTS)) };
        assert_eq!(rc, SQL_ERROR);
        let line = traced.last_line();
        assert_contains(&line, "SQLExecDirect handle=stmt:");
        assert_contains(&line, "statement_text=\"SELECT 1\"");
        assert_contains(&line, "rc=SQL_ERROR sqlstate=08S01");
        for forbidden in [
            "connection_id",
            "statement_id",
            "max_rows",
            "OperationResponse",
            "OperationRequest",
            "Sidecar",
            "sidecar",
            "stderr",
            "grpc",
            "TLS",
            "request",
            "response",
            "proto",
        ] {
            assert_not_contains(&line, forbidden);
        }
        // The line has only the boundary fields: timestamp, tid, function,
        // handle, args, rc, sqlstate.
        assert!(line.starts_with("20"), "timestamp prefix");
        assert!(line.contains(" tid="), "thread id field");
        assert!(
            line.contains(" SQLExecDirect handle=stmt:"),
            "function and handle field"
        );
        assert!(line.contains(" args=["), "args field");
        assert!(
            line.contains("] rc=SQL_ERROR sqlstate=08S01"),
            "return code and sqlstate tail"
        );
    }
}
