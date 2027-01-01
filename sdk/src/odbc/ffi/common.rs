//! Panic firewalls, attribute reply mapping, and request helpers shared by the
//! entrypoints.

use std::panic::{UnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{AttributeResponse, request, response};

use crate::odbc::attributes::{AttributeValue, value_width};
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::error::OdbcError;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;
use crate::sync::take_poison_recovered;

use super::catalog::OdbcText;

/// Write `message` as a `HY000` diagnostic on the handle type's sink.
fn set_handle_diag(handle_type: SQLSMALLINT, object: &HandleObject, message: &str) {
    let diags = match (handle_type, object) {
        (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(env.diags()),
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(dbc.diags()),
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(stmt.diags()),
        (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => Some(desc.diags()),
        _ => None,
    };
    if let Some(diags) = diags {
        diags.set(SqlState::GeneralError, 0, message);
    }
}

/// Poison the handle the caller used and record a `HY000` diagnostic on it.
fn poison_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE, message: &str) -> SQLRETURN {
    if let Some(id) = handles::from_handle(handle)
        && let Some(object) = handles::get(id)
        && object.matches_type(handle_type)
    {
        object.poison();
        set_handle_diag(handle_type, &object, message);
    }
    SQL_ERROR
}

/// Whether `handle` still resolves to a live object of `handle_type`.
fn handle_is_live(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> bool {
    handles::from_handle(handle)
        .and_then(handles::get)
        .is_some_and(|object| object.matches_type(handle_type))
}

/// The surviving parent a freed handle already holds.
///
/// An implicit descriptor stores only its statement id. Resolving that id is a
/// registry look-up, so `guard_with_handle_allow_poisoned` does it.
fn held_parent(object: &HandleObject) -> Option<(SQLSMALLINT, HandleObject)> {
    match object {
        HandleObject::Env(_) => None,
        HandleObject::Dbc(dbc) => Some((SQL_HANDLE_ENV, HandleObject::Env(Arc::clone(dbc.env())))),
        HandleObject::Stmt(stmt) => Some((
            SQL_HANDLE_DBC,
            HandleObject::Dbc(Arc::clone(stmt.connection())),
        )),
        HandleObject::Desc(desc) => match desc.parent() {
            handles::DescriptorParent::Statement(_) => None,
            handles::DescriptorParent::Connection(dbc) => {
                Some((SQL_HANDLE_DBC, HandleObject::Dbc(dbc)))
            }
        },
    }
}

/// The statement id of an implicit descriptor, if `object` is one.
fn implicit_statement_id(object: &HandleObject) -> Option<handles::StmtId> {
    match object {
        HandleObject::Desc(desc) => desc.parent().statement(),
        _ => None,
    }
}

/// Panic firewall for the FFI boundary.
pub(super) fn guard(body: impl FnOnce() -> SQLRETURN + UnwindSafe) -> SQLRETURN {
    let _ = take_poison_recovered();
    match catch_unwind(body) {
        Ok(return_code) => {
            if take_poison_recovered() {
                SQL_ERROR
            } else {
                return_code
            }
        }
        Err(_) => {
            let _ = take_poison_recovered();
            SQL_ERROR
        }
    }
}

/// Panic firewall for a non-ODBC export that returns its own value.
#[cfg(feature = "test-trust-roots")]
pub(super) fn guard_value<T>(fallback: T, body: impl FnOnce() -> T + UnwindSafe) -> T {
    let _ = take_poison_recovered();
    match catch_unwind(body) {
        Ok(value) => {
            if take_poison_recovered() {
                fallback
            } else {
                value
            }
        }
        Err(_) => {
            let _ = take_poison_recovered();
            fallback
        }
    }
}

/// Panic firewall for a non-ODBC export that returns nothing.
#[cfg(feature = "test-trust-roots")]
pub(super) fn guard_unit(body: impl FnOnce() + UnwindSafe) {
    let _ = take_poison_recovered();
    drop(catch_unwind(body));
    let _ = take_poison_recovered();
}

/// Panic firewall that also records a diagnostic on the handle the caller used.
///
/// Without this, a panic would return `SQL_ERROR` while a following
/// `SQLGetDiagRec` reported `SQL_NO_DATA`. A caught panic or a recovered lock
/// poison poisons the handle so a later call cannot reuse broken state.
pub(super) fn guard_with_handle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN + UnwindSafe,
) -> SQLRETURN {
    let _ = take_poison_recovered();
    let object = handles::from_handle(handle).and_then(handles::get);
    // The async gate/poll answers the call before the body runs, so a poisoned
    // statement with a completed async operation can still deliver its result
    // and clear the slot instead of staying unfreeable.
    if let Some(return_code) = crate::odbc::async_exec::gate_and_poll(handle_type, object.as_ref())
    {
        if take_poison_recovered() {
            return poison_handle(
                handle_type,
                handle,
                "Internal error: a handle lock was poisoned by a caught panic",
            );
        }
        return return_code;
    }
    if take_poison_recovered() {
        return poison_handle(
            handle_type,
            handle,
            "Internal error: a handle lock was poisoned by a caught panic",
        );
    }
    if let Some(object) = object.as_ref()
        && object.matches_type(handle_type)
        && object.is_poisoned()
    {
        set_handle_diag(
            handle_type,
            object,
            "Internal error: the handle is unusable after a caught panic or recovered lock poison",
        );
        return SQL_ERROR;
    }
    match catch_unwind(body) {
        Ok(return_code) => {
            if take_poison_recovered() {
                poison_handle(
                    handle_type,
                    handle,
                    "Internal error: a handle lock was poisoned by a caught panic",
                )
            } else {
                return_code
            }
        }
        Err(_) => {
            let _ = take_poison_recovered();
            poison_handle(
                handle_type,
                handle,
                "Internal error: a panic was caught at the ODBC boundary",
            )
        }
    }
}

/// Panic firewall for teardown and diagnostic reads that must still run on a
/// poisoned handle.
///
/// The entry poison gate is skipped and a recovered lock poison in the body
/// does not change the return code, but it still poisons the handle. A caught
/// panic poisons the handle and records `HY000`.
pub(super) fn guard_with_handle_allow_poisoned(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN + UnwindSafe,
) -> SQLRETURN {
    let _ = take_poison_recovered();
    let object = handles::from_handle(handle).and_then(handles::get);
    // Poison the object resolved before the body: a teardown body may have
    // freed the handle, and the captured object still carries its parent.
    // When the handle is already gone, poison that surviving parent so a
    // panic or recovered lock poison during teardown cannot leave it usable.
    // The statement look-up stays in this boundary: production registry
    // look-ups are allowed only at the extractor and firewall sites.
    let surviving_parent = |object: &HandleObject| {
        if let Some(stmt_id) = implicit_statement_id(object) {
            return handles::get_stmt(stmt_id)
                .map(|stmt| (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)));
        }
        held_parent(object)
    };
    let poison_object = || {
        if let Some(object) = object.as_ref()
            && object.matches_type(handle_type)
        {
            object.poison();
            if !handle_is_live(handle_type, handle)
                && let Some((_, parent)) = surviving_parent(object)
            {
                parent.poison();
            }
        }
    };
    if let Some(return_code) = crate::odbc::async_exec::gate_and_poll(handle_type, object.as_ref())
    {
        if take_poison_recovered() {
            poison_object();
        }
        return return_code;
    }
    if take_poison_recovered() {
        poison_object();
    }
    match catch_unwind(body) {
        Ok(return_code) => {
            if take_poison_recovered() {
                poison_object();
            }
            return_code
        }
        Err(_) => {
            let _ = take_poison_recovered();
            if handle_is_live(handle_type, handle) {
                poison_handle(
                    handle_type,
                    handle,
                    "Internal error: a panic was caught at the ODBC boundary",
                )
            } else {
                poison_object();
                if let Some((parent_type, parent)) = object.as_ref().and_then(surviving_parent) {
                    set_handle_diag(
                        parent_type,
                        &parent,
                        "Internal error: a panic was caught at the ODBC boundary",
                    );
                }
                SQL_ERROR
            }
        }
    }
}

/// Free a handle through the allow-poisoned firewall.
pub(super) fn free_handle_guarded(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    guard_with_handle_allow_poisoned(handle_type, handle, || {
        super::allocation::free_handle_impl(handle_type, handle)
    })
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
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::sync::MutexExt;

    use super::*;

    /// Poison `mutex` by panicking while holding its lock.
    fn poison_mutex<T>(mutex: &Mutex<T>) {
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = mutex.lock_recover();
                panic!("poison the lock");
            }))
            .is_err()
        );
    }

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
    fn poisoned_handle_rejects_guard_with_handle_without_running_the_body() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());

        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        assert!(handles::get_env(env).expect("env").is_poisoned());

        let ran = AtomicBool::new(false);
        let return_code = guard_with_handle(SQL_HANDLE_ENV, handle, || {
            ran.store(true, Ordering::Relaxed);
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(!ran.load(Ordering::Relaxed), "the body must not run");

        let records = handles::get_env(env).expect("env").diags().records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(
            records[0].message,
            "Internal error: the handle is unusable after a caught panic or recovered lock poison"
        );

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn guard_with_handle_allow_poisoned_still_runs_on_a_poisoned_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        handles::get_env(env).expect("env").poison();

        let ran = AtomicBool::new(false);
        let return_code = guard_with_handle_allow_poisoned(SQL_HANDLE_ENV, handle, || {
            ran.store(true, Ordering::Relaxed);
            SQL_SUCCESS_WITH_INFO
        });
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert!(ran.load(Ordering::Relaxed));

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn sql_free_handle_frees_a_poisoned_environment() {
        let (_temp, handle) = {
            use crate::config::test_support::TestDriverKey;
            let key = TestDriverKey::empty();
            let mut handle: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: `handle` is writable and the input handle is null.
            assert_eq!(
                unsafe {
                    crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle)
                },
                SQL_SUCCESS
            );
            (key, handle)
        };
        let id = handles::from_handle(handle).expect("handle");
        handles::get(id).expect("object").poison();

        // SAFETY: the environment handle is live and poisoned.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, handle) },
            SQL_SUCCESS
        );
        assert!(handles::get(id).is_none());
    }

    #[test]
    fn recovered_lock_poison_in_guard_with_handle_poisons_the_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let mutex = Mutex::new(0);
        poison_mutex(&mutex);

        let return_code = guard_with_handle(SQL_HANDLE_ENV, handle, || {
            assert_eq!(*mutex.lock_recover(), 0);
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(handles::get_env(env).expect("env").is_poisoned());
        let records = handles::get_env(env).expect("env").diags().records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(
            records[0].message,
            "Internal error: a handle lock was poisoned by a caught panic"
        );

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn recovered_lock_poison_in_guard_returns_sql_error() {
        let mutex = Mutex::new(0);
        poison_mutex(&mutex);

        let return_code = guard(|| {
            assert_eq!(*mutex.lock_recover(), 0);
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_ERROR);
        // The recovery is consumed by the firewall.
        assert!(!take_poison_recovered());
    }

    #[test]
    fn poisoned_handle_with_mismatched_type_is_invalid_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        handles::get_env(env).expect("env").poison();

        let mut count: SQLSMALLINT = 0;
        // SAFETY: the token is live; `count` is writable. `SQLNumResultCols`
        // resolves the handle as SQL_HANDLE_STMT and rejects the mismatched
        // type before the poison gate applies.
        let return_code = unsafe { crate::odbc::ffi::SQLNumResultCols(handle, &mut count) };
        assert_eq!(return_code, SQL_INVALID_HANDLE);

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn panic_in_allow_poisoned_guard_poisons_the_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());

        assert_eq!(
            guard_with_handle_allow_poisoned(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        let object = handles::get_env(env).expect("env");
        assert!(object.is_poisoned());
        let records = object.diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(
            records[0].message,
            "Internal error: a panic was caught at the ODBC boundary"
        );

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn poisoned_handle_still_answers_diagnostic_reads() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );

        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = 0;
        let mut message = [0u8; 128];
        let mut message_length: SQLSMALLINT = 0;
        // SAFETY: all buffers are sized for the call and the handle is live.
        let return_code = unsafe {
            crate::odbc::ffi::SQLGetDiagRec(
                SQL_HANDLE_ENV,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut message_length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&state[..5], b"HY000");

        let mut count: SQLINTEGER = 0;
        // SAFETY: `count` is writable and the handle is live.
        let return_code = unsafe {
            crate::odbc::ffi::SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                0,
                SQL_DIAG_NUMBER_FOR_TEST,
                (&mut count as *mut SQLINTEGER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(count, 1);

        let mut field_state = [0u8; 6];
        let mut field_length: SQLSMALLINT = 0;
        // SAFETY: `field_state` is writable and the handle is live.
        let return_code = unsafe {
            crate::odbc::ffi::SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                1,
                SQL_DIAG_SQLSTATE_FOR_TEST,
                field_state.as_mut_ptr().cast(),
                field_state.len() as SQLSMALLINT,
                &mut field_length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&field_state[..5], b"HY000");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    const SQL_DIAG_NUMBER_FOR_TEST: SQLSMALLINT = 2;
    const SQL_DIAG_SQLSTATE_FOR_TEST: SQLSMALLINT = 4;

    #[test]
    fn statement_on_a_poisoned_connection_is_rejected_and_still_freeable() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc object");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let desc = handles::alloc_desc(dbc).expect("desc");
        dbc_object.poison();
        drop(dbc_object);

        let stmt_handle = handles::to_handle(stmt.get());
        let mut count: SQLSMALLINT = -1;
        // SAFETY: the statement token is live and `count` is writable.
        let return_code = unsafe { crate::odbc::ffi::SQLNumResultCols(stmt_handle, &mut count) };
        assert_eq!(return_code, SQL_ERROR);
        let stmt_object = handles::get_stmt(stmt).expect("stmt");
        let records = stmt_object.diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(
            records[0].message,
            "Internal error: the handle is unusable after a caught panic or recovered lock poison"
        );

        // An explicit descriptor inherits its connection's poison state.
        let desc_handle = handles::to_handle(desc.get());
        assert!(handles::get(desc.get()).expect("desc object").is_poisoned());

        // SAFETY: the descriptors and statement tokens are live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_DESC, desc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeStmt(stmt_handle, SQL_DROP) },
            SQL_SUCCESS
        );
        assert!(handles::get_stmt(stmt).is_none());

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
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

    #[test]
    fn poisoned_connection_clears_need_data_and_poisons_implicit_descriptors() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc object");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));
        dbc_object.poison();
        drop(dbc_object);

        assert!(statement.is_poisoned());
        assert!(
            !statement.has_data_at_execution(),
            "connection poison clears an active need-data sequence"
        );
        assert!(statement.ard().is_poisoned());
        assert!(statement.apd().is_poisoned());
        assert!(statement.ird().is_poisoned());
        assert!(statement.ipd().is_poisoned());

        let stmt_handle = handles::to_handle(stmt.get());
        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeStmt(stmt_handle, SQL_DROP) },
            SQL_SUCCESS
        );
        assert!(handles::get_stmt(stmt).is_none());
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoned_environment_propagates_to_connections_and_statements() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc object");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));
        handles::get_env(env).expect("env").poison();

        assert!(dbc_object.is_poisoned());
        assert!(statement.is_poisoned());
        assert!(!statement.has_data_at_execution());

        let stmt_handle = handles::to_handle(stmt.get());
        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeStmt(stmt_handle, SQL_DROP) },
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoned_statement_with_completed_async_op_polls_and_frees() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.begin_async(crate::odbc::async_exec::EntryFunction::SqlExecDirect));
        statement.finish_async(SQL_ERROR);
        statement.poison();

        let handle = handles::to_handle(stmt.get());
        let _scope = crate::odbc::async_exec::enter_function(
            crate::odbc::async_exec::EntryFunction::SqlExecDirect,
        );
        let return_code = guard_with_handle(SQL_HANDLE_STMT, handle, || SQL_SUCCESS);
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            !statement.has_async_in_flight(),
            "the poll clears the completed operation"
        );

        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeStmt(handle, SQL_DROP) },
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoned_statement_with_running_async_op_still_reports_still_executing() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.begin_async(crate::odbc::async_exec::EntryFunction::SqlExecDirect));
        statement.poison();

        let handle = handles::to_handle(stmt.get());
        let _scope = crate::odbc::async_exec::enter_function(
            crate::odbc::async_exec::EntryFunction::SqlExecDirect,
        );
        let return_code = guard_with_handle(SQL_HANDLE_STMT, handle, || SQL_SUCCESS);
        assert_eq!(return_code, SQL_STILL_EXECUTING);
        assert!(statement.has_async_in_flight());

        statement.finish_async(SQL_ERROR);
        assert_eq!(handles::free(SQL_HANDLE_STMT, handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn complete_async_polls_a_poisoned_statement() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        dbc_object
            .attributes()
            .set_async_enable(crate::odbc::SQL_ASYNC_ENABLE_ON);
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.begin_async(crate::odbc::async_exec::EntryFunction::SqlExecDirect));
        statement.finish_async(SQL_ERROR);
        statement.poison();

        let handle = handles::to_handle(stmt.get());
        let mut ret_code: SQLRETURN = 0;
        // SAFETY: `ret_code` is writable and the statement handle is live.
        let return_code =
            unsafe { crate::odbc::ffi::SQLCompleteAsync(SQL_HANDLE_STMT, handle, &mut ret_code) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(ret_code, SQL_ERROR);
        assert!(!statement.has_async_in_flight());

        assert_eq!(handles::free(SQL_HANDLE_STMT, handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn allow_poisoned_guard_poisons_the_handle_on_recovered_lock_poison() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let mutex = Mutex::new(0);
        poison_mutex(&mutex);

        let return_code = guard_with_handle_allow_poisoned(SQL_HANDLE_ENV, handle, || {
            assert_eq!(*mutex.lock_recover(), 0);
            SQL_SUCCESS_WITH_INFO
        });
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert!(handles::get_env(env).expect("env").is_poisoned());

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn panic_with_mismatched_handle_type_does_not_poison_the_object() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());

        assert_eq!(
            guard_with_handle(SQL_HANDLE_DBC, handle, || panic!("boom")),
            SQL_ERROR
        );
        assert!(!handles::get_env(env).expect("env").is_poisoned());

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn copy_desc_rejects_a_poisoned_source_descriptor() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let source = handles::alloc_desc(dbc).expect("source");
        let target = handles::alloc_desc(dbc).expect("target");
        handles::get_desc(source).expect("source").poison_own();

        let source_handle = handles::to_handle(source.get());
        let target_handle = handles::to_handle(target.get());
        // SAFETY: both descriptor handles are live.
        let return_code = unsafe { crate::odbc::ffi::SQLCopyDesc(source_handle, target_handle) };
        assert_eq!(return_code, SQL_ERROR);
        let records = handles::get_desc(target).expect("target").diags().records();
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_DESC, source_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_DESC, target_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn guard_err_branch_clears_the_recovered_poison_flag() {
        let mutex = Mutex::new(0);
        poison_mutex(&mutex);
        let return_code = guard(|| {
            let _ = *mutex.lock_recover();
            panic!("boom");
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(!take_poison_recovered());
    }

    #[cfg(feature = "test-trust-roots")]
    #[test]
    fn guard_value_err_branch_clears_the_recovered_poison_flag() {
        let mutex = Mutex::new(0);
        poison_mutex(&mutex);
        let value = guard_value(7, || {
            let _ = *mutex.lock_recover();
            panic!("boom");
        });
        assert_eq!(value, 7);
        assert!(!take_poison_recovered());
    }

    #[test]
    fn recovered_lock_poison_in_the_async_gate_poisons_the_handle() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        poison_mutex(dbc_object.statements());

        let handle = handles::to_handle(stmt.get());
        let ran = AtomicBool::new(false);
        let return_code = guard_with_handle(SQL_HANDLE_STMT, handle, || {
            ran.store(true, Ordering::Relaxed);
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(!ran.load(Ordering::Relaxed), "the body must not run");
        assert!(statement.is_poisoned());
        let records = statement.diags().records();
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_STMT, handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn recovered_lock_poison_in_the_async_gate_blocks_and_poisons_the_handle() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let other = handles::alloc_stmt(dbc).expect("other");
        let statement = handles::get_stmt(stmt).expect("stmt");
        let other_statement = handles::get_stmt(other).expect("other");
        assert!(other_statement.begin_async(crate::odbc::async_exec::EntryFunction::SqlExecDirect));
        poison_mutex(dbc_object.statements());

        let handle = handles::to_handle(stmt.get());
        let ran = AtomicBool::new(false);
        let return_code = guard_with_handle(SQL_HANDLE_STMT, handle, || {
            ran.store(true, Ordering::Relaxed);
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(!ran.load(Ordering::Relaxed), "the body must not run");
        assert!(statement.is_poisoned());
        assert!(!other_statement.is_poisoned());
        let records = statement.diags().records();
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_STMT, handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(other.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoning_an_implicit_descriptor_poisons_its_statement_and_siblings() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        let ard_handle = statement.descriptor_handles()[0];
        handles::get(ard_handle).expect("ard").poison();

        assert!(statement.is_poisoned());
        assert!(statement.ard().is_poisoned());
        assert!(statement.apd().is_poisoned());
        assert!(statement.ird().is_poisoned());
        assert!(statement.ipd().is_poisoned());

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn freeing_an_explicit_descriptor_poisons_its_connection_on_recovered_lock_poison() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let desc = handles::alloc_desc(dbc).expect("desc");
        let desc_handle = handles::to_handle(desc.get());
        poison_mutex(dbc_object.statements());

        // SAFETY: the descriptor handle is live.
        let return_code = unsafe { crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_DESC, desc_handle) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert!(handles::get_desc(desc).is_none());
        assert!(dbc_object.is_poisoned());

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn copy_desc_reports_a_poisoned_source_before_the_need_data_gate() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let source = handles::alloc_desc(dbc).expect("source");
        handles::get_desc(source).expect("source").poison_own();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));
        let target_handle = handles::to_handle(statement.descriptor_handles()[0]);
        let source_handle = handles::to_handle(source.get());

        // SAFETY: both descriptor handles are live.
        let return_code = unsafe { crate::odbc::ffi::SQLCopyDesc(source_handle, target_handle) };
        assert_eq!(return_code, SQL_ERROR);
        let records = statement.ard().diags().records();
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(handles::free(SQL_HANDLE_DESC, source_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoning_a_statement_discards_a_streamed_output_phase() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.install_streamed_outputs(
            vec![handles::StreamedSet {
                parameters: Vec::new(),
                current: None,
                completed: false,
                bound_bindings: Vec::new(),
                bound_outputs: Vec::new(),
            }],
            true,
        );
        assert!(statement.has_streamed_phase());

        statement.poison();
        assert!(!statement.has_streamed_phase());
        assert!(!statement.has_streamed_pending());

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn poisoned_connected_dbc_can_disconnect_and_free() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        dbc_object.poison();

        let dbc_handle = handles::to_handle(dbc.get());
        // SAFETY: the connection handle is live and poisoned.
        let disconnect = unsafe { crate::odbc::ffi::SQLDisconnect(dbc_handle) };
        assert!(
            disconnect == SQL_SUCCESS || disconnect == SQL_SUCCESS_WITH_INFO,
            "poisoned disconnect returned {disconnect}"
        );
        assert!(!dbc_object.is_connected());
        assert!(handles::get_stmt(stmt).is_none());

        // SAFETY: the connection and environment handles are live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLFreeConnect(dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLFreeHandle(SQL_HANDLE_ENV, handles::to_handle(env.get()))
            },
            SQL_SUCCESS
        );
    }

    #[test]
    fn panic_after_free_poisons_the_surviving_parent() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let env_handle = handles::to_handle(env.get());

        let return_code = guard_with_handle_allow_poisoned(SQL_HANDLE_DBC, dbc_handle, || {
            assert_eq!(
                handles::free(SQL_HANDLE_DBC, dbc_handle),
                SQL_SUCCESS,
                "the body frees the connection before panicking"
            );
            panic!("boom after free");
        });
        assert_eq!(return_code, SQL_ERROR);
        assert!(handles::get_dbc(dbc).is_none());
        let env_object = handles::get_env(env).expect("env");
        assert!(env_object.is_poisoned());
        let records = env_object.diags().records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(
            records[0].message,
            "Internal error: a panic was caught at the ODBC boundary"
        );

        let mut child: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `child` is writable and the environment handle is live.
        assert_eq!(
            unsafe { crate::odbc::ffi::SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut child) },
            SQL_ERROR
        );
        assert!(child.is_null());
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }
}
