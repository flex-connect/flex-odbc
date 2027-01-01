//! Handle allocation and teardown entrypoints.

use crate::odbc::connect::{alloc_connect, finish_alloc_connect_error};
use crate::odbc::diag::SqlState;
use crate::odbc::handles;
use crate::odbc::*;
use crate::sidecar::env_handshake_deadline;

use super::common::{
    DbcCtx, EnvCtx, StmtCtx, finish, guard_with_handle, guard_with_handle_allow_poisoned,
};
use super::statement::{executing_gate, notify_free_stmt};

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static PANIC_AFTER_ESTABLISH: Cell<bool> = const { Cell::new(false) };
    static PANIC_ON_FREE: Cell<bool> = const { Cell::new(false) };
}

/// Arm or disarm the test-only panic injected before `establish_sidecar`.
#[cfg(test)]
pub(crate) fn set_panic_after_establish(armed: bool) {
    PANIC_AFTER_ESTABLISH.with(|flag| flag.set(armed));
}

#[cfg(test)]
fn panic_after_establish() -> bool {
    PANIC_AFTER_ESTABLISH.with(Cell::get)
}

/// Arm or disarm the test-only panic injected at the start of `free_handle_impl`.
#[cfg(test)]
pub(crate) fn set_panic_on_free(armed: bool) {
    PANIC_ON_FREE.with(|flag| flag.set(armed));
}

#[cfg(test)]
fn panic_on_free() -> bool {
    PANIC_ON_FREE.with(Cell::get)
}

/// Frees a freshly allocated environment token unless it is committed to the
/// caller's output handle.
struct EnvRollback {
    id: handles::EnvId,
    armed: bool,
}

impl EnvRollback {
    fn new(id: handles::EnvId) -> Self {
        Self { id, armed: true }
    }

    fn commit(&mut self) {
        self.armed = false;
    }
}

impl Drop for EnvRollback {
    fn drop(&mut self) {
        if self.armed {
            let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(self.id.get()));
        }
    }
}

/// The body of `SQLAllocHandle`, shared with the ODBC 2.x wrappers.
///
/// # Safety
///
/// `output_handle` must be null or writable for one `SQLHANDLE`.
pub(super) unsafe fn alloc_handle_impl(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    if output_handle.is_null() {
        return SQL_INVALID_HANDLE;
    }
    // SAFETY: checked non-null above.
    unsafe { output_handle.write_unaligned(SQL_NULL_HANDLE) };

    match handle_type {
        SQL_HANDLE_ENV => {
            let (env_id, env) = handles::alloc_env_object();
            let mut rollback = EnvRollback::new(env_id);
            #[cfg(test)]
            if panic_after_establish() {
                panic!("test panic before establish_sidecar");
            }
            if let Err(error) = env.establish_sidecar() {
                // Environment allocation has no handle to carry a
                // diagnostic, so the details go to stderr.
                crate::trace::warn(format_args!(
                    "flex-odbc: SQLAllocHandle(ENV) failed: {error}"
                ));
                return SQL_ERROR;
            }
            if crate::sync::poison_recovered() {
                // Roll back the token and the sidecar session instead of
                // publishing a handle the firewall will reject.
                drop(rollback);
                env.dissolve(env_handshake_deadline());
                return SQL_ERROR;
            }
            rollback.commit();
            // SAFETY: checked non-null above.
            unsafe { output_handle.write_unaligned(handles::to_handle(env_id.get())) };
            SQL_SUCCESS
        }
        SQL_HANDLE_DBC => {
            let Ok(EnvCtx { env_id, env }) = EnvCtx::resolve(input_handle) else {
                return SQL_INVALID_HANDLE;
            };
            match alloc_connect(env_id, &env) {
                Ok(allocated) => {
                    if crate::sync::poison_recovered() {
                        // Roll back the token and the sidecar connection
                        // instead of publishing a handle the firewall rejects.
                        let handle = handles::to_handle(allocated.id.get());
                        let _ = handles::free(SQL_HANDLE_DBC, handle);
                        allocated.dbc.release();
                        return SQL_ERROR;
                    }
                    // SAFETY: checked non-null above.
                    unsafe {
                        output_handle.write_unaligned(handles::to_handle(allocated.id.get()))
                    };
                    finish(env.diags(), &env, Ok(allocated.outcome))
                }
                Err(error) => finish_alloc_connect_error(&env, error),
            }
        }
        SQL_HANDLE_STMT | SQL_HANDLE_DESC => {
            let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(input_handle) else {
                return SQL_INVALID_HANDLE;
            };
            // Diagnostics belong on the parent handle this call operates on.
            dbc.diags().clear();
            if !dbc.is_connected() {
                dbc.diags()
                    .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
                return SQL_ERROR;
            }
            // Statements and descriptors share the connection's
            // allocation gate and diagnostic behavior.
            let dbc_id = dbc.handle();
            let allocated = if handle_type == SQL_HANDLE_STMT {
                handles::alloc_stmt(dbc_id).map(handles::StmtId::get)
            } else {
                handles::alloc_desc(dbc_id).map(handles::DescId::get)
            };
            match allocated {
                Some(id) => {
                    if crate::sync::poison_recovered() {
                        // Roll back the token instead of publishing a handle
                        // the firewall rejects.
                        let _ = handles::free(handle_type, handles::to_handle(id));
                        return SQL_ERROR;
                    }
                    // SAFETY: checked non-null above.
                    unsafe { output_handle.write_unaligned(handles::to_handle(id)) };
                    SQL_SUCCESS
                }
                None => SQL_INVALID_HANDLE,
            }
        }
        _ => SQL_ERROR,
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLAllocHandle(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    // When allocation fails, the diagnostic belongs on the parent handle.
    let parent_type = match handle_type {
        SQL_HANDLE_DBC => SQL_HANDLE_ENV,
        SQL_HANDLE_STMT | SQL_HANDLE_DESC => SQL_HANDLE_DBC,
        _ => 0,
    };
    let body = || {
        guard_with_handle(parent_type, input_handle, || {
            // SAFETY: the application guarantees a null or writable
            // `output_handle`; `alloc_handle_impl` checks it for null.
            unsafe { alloc_handle_impl(handle_type, input_handle, output_handle) }
        })
    };
    let format_args = move || {
        format!(
            "handle_type={handle_type} output_handle={}",
            super::trace::pointer(output_handle)
        )
    };
    if handle_type == SQL_HANDLE_ENV {
        super::trace::traced_alloc_env("SQLAllocHandle", output_handle, body, format_args)
    } else {
        super::trace::traced_handle(
            "SQLAllocHandle",
            parent_type,
            input_handle,
            body,
            format_args,
        )
    }
}

/// The body of `SQLFreeHandle`, shared with the ODBC 2.x wrappers.
pub(super) fn free_handle_impl(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    #[cfg(test)]
    if panic_on_free() {
        panic!("test panic in free_handle_impl");
    }
    if handles::from_handle(handle).is_none() {
        return SQL_INVALID_HANDLE;
    }

    match handle_type {
        SQL_HANDLE_DBC => {
            let dbc = DbcCtx::resolve(handle).ok().map(|ctx| ctx.dbc);
            // The child check and removal are atomic inside `handles::free`;
            // tear down the sidecar connection only after the handle is
            // actually freed, so a concurrent child allocation that keeps
            // the DBC live never loses an established connection.
            let result = handles::free(handle_type, handle);
            if result == SQL_SUCCESS
                && let Some(dbc) = dbc
            {
                dbc.release();
            }
            return result;
        }
        SQL_HANDLE_ENV => {
            let env = EnvCtx::resolve(handle).ok().map(|ctx| ctx.env);
            let result = handles::free(handle_type, handle);
            if result == SQL_SUCCESS
                && let Some(env) = env
            {
                // Stop and join the idle timer, then send `free_env` only
                // to a channel that is still open. An idle-closed channel
                // already ended its server session and sends nothing.
                env.dissolve(env_handshake_deadline());
            }
            return result;
        }
        SQL_HANDLE_STMT => {
            // A statement in `SQL_NEED_DATA` cannot be freed; the handle
            // stays valid so the sequence can continue or be cancelled.
            if let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve(handle) {
                if stmt.has_data_at_execution() {
                    stmt.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: the statement is in SQL_NEED_DATA",
                    );
                    return SQL_ERROR;
                }
                if let Some(return_code) = executing_gate(&stmt) {
                    return return_code;
                }
                notify_free_stmt(&stmt);
            }
        }
        _ => {}
    }

    handles::free(handle_type, handle)
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFreeHandle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLFreeHandle",
        handle_type,
        handle,
        || {
            guard_with_handle_allow_poisoned(handle_type, handle, || {
                free_handle_impl(handle_type, handle)
            })
        },
        move || format!("handle_type={handle_type}"),
    )
}

#[cfg(test)]
#[path = "tests/allocation_unaligned.rs"]
mod unaligned;

#[cfg(test)]
mod tests {
    use super::*;

    use crate::config::test_support::TestDriverKey;

    fn config_failed_environment() -> (TestDriverKey, SQLHANDLE) {
        let key = TestDriverKey::empty();
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) },
            SQL_SUCCESS
        );
        // The environment keeps the failure it recorded during allocation.
        (key, handle)
    }

    fn allocate_dbc(env: SQLHANDLE) -> SQLHANDLE {
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and `env` is a live environment handle.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut handle) },
            SQL_SUCCESS
        );
        assert!(!handle.is_null());
        handle
    }

    fn env_id(handle: SQLHANDLE) -> usize {
        handles::from_handle(handle).expect("handle")
    }

    #[test]
    fn alloc_handle_dbc_on_config_failed_env_is_host_only() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let dbc_id = env_id(dbc_handle);
        let dbc = handles::get_dbc(handles::DbcId::from(dbc_id)).expect("dbc");
        assert_eq!(dbc.connection_id(), handles::WireConnId::new(0));
        assert!(!dbc.is_connected());
        let env = handles::get_env(handles::EnvId::from(env_id(env_handle))).expect("env");
        assert!(handles::lock(env.connections()).contains_key(&dbc_id));

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_stmt_on_config_failed_dbc_is_08003() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let mut stmt: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `stmt` is writable and `dbc_handle` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc_handle, &mut stmt) },
            SQL_ERROR
        );
        assert!(stmt.is_null());
        let dbc = handles::get_dbc(handles::DbcId::from(env_id(dbc_handle))).expect("dbc");
        assert_eq!(dbc.diags().records()[0].state_str(), "08003");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_desc_on_config_failed_dbc_is_08003() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let mut desc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `desc` is writable and `dbc_handle` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DESC, dbc_handle, &mut desc) },
            SQL_ERROR
        );
        assert!(desc.is_null());
        let dbc = handles::get_dbc(handles::DbcId::from(env_id(dbc_handle))).expect("dbc");
        assert_eq!(dbc.diags().records()[0].state_str(), "08003");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn free_handle_env_with_live_config_failed_dbc_is_hy010() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        // SAFETY: both handles are live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_ERROR
        );
        let env = handles::get_env(handles::EnvId::from(env_id(env_handle))).expect("env");
        assert_eq!(env.diags().records()[0].state_str(), "HY010");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn free_handle_dbc_on_config_failed_env_succeeds_without_sidecar() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        // SAFETY: both handles are live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        let env = handles::get_env(handles::EnvId::from(env_id(env_handle))).expect("env");
        assert!(handles::lock(env.connections()).is_empty());
        assert!(!env.has_sidecar());

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    /// Freeing a statement in `SQL_NEED_DATA` is `HY010`, and the reference's
    /// "if SQLFreeHandle returns SQL_ERROR, the handle is still valid" rule
    /// leaves the handle and its sequence intact.
    #[test]
    fn free_handle_stmt_is_hy010_during_need_data_and_keeps_the_handle() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));

        let handle = handles::to_handle(stmt.get());
        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handle) },
            SQL_ERROR,
            "freeing a statement in need-data is a sequence error"
        );
        let statement = handles::get_stmt(stmt).expect("the handle stays valid");
        assert_eq!(
            statement
                .diags()
                .records()
                .first()
                .map(|record| record.state_str()),
            Some("HY010")
        );

        // The sequence can still finish; with need-data cleared the free
        // succeeds and the token is invalid.
        statement.clear_data_at_execution();
        // SAFETY: the statement handle is still live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handle) },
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

    /// A statement poisoned while in `SQL_NEED_DATA` clears the sequence, so
    /// `SQLFreeHandle(SQL_HANDLE_STMT)` succeeds instead of returning `HY010`.
    #[test]
    fn free_handle_stmt_succeeds_on_a_poisoned_need_data_statement() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            Vec::new(),
            vec![1],
        ));
        statement.poison();
        assert!(
            !statement.has_data_at_execution(),
            "poison clears an active need-data sequence"
        );

        let handle = handles::to_handle(stmt.get());
        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handle) },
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

    struct EstablishPanicReset;
    impl Drop for EstablishPanicReset {
        fn drop(&mut self) {
            set_panic_after_establish(false);
        }
    }

    struct AllocDbcPanicReset;
    impl Drop for AllocDbcPanicReset {
        fn drop(&mut self) {
            crate::odbc::connect::set_panic_after_alloc_dbc(false);
        }
    }

    #[test]
    fn alloc_handle_env_frees_the_token_when_establish_panics() {
        let before = handles::live_handles();
        let _reset = EstablishPanicReset;
        set_panic_after_establish(true);
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and the input handle is null.
        let result = unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) };
        assert_eq!(result, SQL_ERROR);
        assert!(handle.is_null());
        assert_eq!(handles::live_handles(), before);
    }

    #[test]
    fn alloc_handle_dbc_frees_the_token_when_alloc_connect_panics() {
        let (_temp, env_handle) = config_failed_environment();
        let before = handles::live_handles();
        let _reset = AllocDbcPanicReset;
        crate::odbc::connect::set_panic_after_alloc_dbc(true);
        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and `env_handle` is live.
        let result = unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) };
        assert_eq!(result, SQL_ERROR);
        assert!(dbc.is_null());
        assert_eq!(handles::live_handles(), before);
        // SAFETY: the environment handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    /// Poison `mutex` by panicking while holding its lock.
    fn poison_mutex<T>(mutex: &std::sync::Mutex<T>) {
        use crate::sync::MutexExt;
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = mutex.lock_recover();
                panic!("poison the lock");
            }))
            .is_err()
        );
    }

    #[test]
    fn alloc_handle_dbc_rolls_back_when_a_lock_poison_is_recovered() {
        let (_temp, env_handle) = config_failed_environment();
        let env = handles::get_env(handles::EnvId::from(env_id(env_handle))).expect("env");
        let before = handles::live_handles();
        poison_mutex(env.connections());

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and `env_handle` is live.
        let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) };
        assert_eq!(return_code, SQL_ERROR);
        assert!(dbc.is_null());
        assert_eq!(handles::live_handles(), before);
        assert!(env.is_poisoned());
        assert_eq!(env.diags().records()[0].state_str(), "HY000");

        // SAFETY: the environment handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_desc_rolls_back_when_a_lock_poison_is_recovered() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let dbc_handle = handles::to_handle(dbc.get());
        let before = handles::live_handles();
        poison_mutex(dbc_object.descriptors());

        let mut desc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `desc` is writable and `dbc_handle` is live.
        let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_DESC, dbc_handle, &mut desc) };
        assert_eq!(return_code, SQL_ERROR);
        assert!(desc.is_null());
        assert_eq!(handles::live_handles(), before);
        assert!(dbc_object.is_poisoned());
        assert_eq!(dbc_object.diags().records()[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_stmt_rolls_back_when_a_lock_poison_is_recovered() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        dbc_object.mark_connected();
        let dbc_handle = handles::to_handle(dbc.get());
        let before = handles::live_handles();
        poison_mutex(dbc_object.statements());

        // The async gate reads `dbc.statements` before the body, so call the
        // allocation body directly to exercise its rollback branch.
        let mut stmt: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `stmt` is writable and `dbc_handle` is live.
        let return_code = unsafe { alloc_handle_impl(SQL_HANDLE_STMT, dbc_handle, &mut stmt) };
        let _ = crate::sync::take_poison_recovered();
        assert_eq!(return_code, SQL_ERROR);
        assert!(stmt.is_null());
        assert_eq!(handles::live_handles(), before);

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }
}
