//! `SQLCompleteAsync`: the statement-level asynchronous completion poll.

use crate::odbc::handles::{self, AsyncPoll};
use crate::odbc::*;

use super::common::{DbcCtx, StmtCtx, guard};

/// `SQLCompleteAsync`: poll an asynchronous statement operation without
/// repeating the original function's arguments.
///
/// The handle check runs first: `HandleType` must be `SQL_HANDLE_DBC` or
/// `SQL_HANDLE_STMT` and name a valid live handle of that type, otherwise
/// `SQL_INVALID_HANDLE` with no diagnostic. A null `AsyncRetCodePtr` is
/// `SQL_ERROR`, also with no diagnostic. A valid DBC is `SQL_ERROR` (async is
/// statement-level only), and a valid statement with effective
/// `SQL_ATTR_ASYNC_ENABLE` OFF is `SQL_ERROR`. With async enabled, no
/// operation in progress is `SQL_NO_DATA`; an in-progress operation returns
/// `SQL_SUCCESS` and writes `SQL_STILL_EXECUTING` or the operation's final
/// return code to `AsyncRetCodePtr`. The first delivery of the final code
/// clears the in-flight record. This function posts no diagnostic itself; the
/// completed operation's records stay on the statement.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCompleteAsync(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    async_ret_code_ptr: *mut SQLRETURN,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLCompleteAsync",
        handle_type,
        handle,
        || {
            guard(|| {
                // SAFETY: forwarded from the caller; the pointer was checked
                // non-null before the write.
                unsafe { complete_async(handle_type, handle, async_ret_code_ptr) }
            })
        },
        move || {
            format!(
                "async_ret_code={}",
                crate::odbc::ffi::trace::pointer(async_ret_code_ptr)
            )
        },
    )
}

unsafe fn complete_async(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    async_ret_code_ptr: *mut SQLRETURN,
) -> SQLRETURN {
    if handles::from_handle(handle).is_none() {
        return SQL_INVALID_HANDLE;
    }
    match handle_type {
        SQL_HANDLE_DBC => {
            if DbcCtx::resolve(handle).is_err() {
                return SQL_INVALID_HANDLE;
            }
            SQL_ERROR
        }
        SQL_HANDLE_STMT => {
            let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve(handle) else {
                return SQL_INVALID_HANDLE;
            };
            if async_ret_code_ptr.is_null() {
                return SQL_ERROR;
            }
            let dbc = stmt.connection();
            if !stmt
                .attributes()
                .async_enabled(dbc.attributes().async_enable())
            {
                return SQL_ERROR;
            }
            match stmt.poll_async() {
                AsyncPoll::None => SQL_NO_DATA,
                AsyncPoll::Running => {
                    // SAFETY: `async_ret_code_ptr` was checked non-null and is
                    // the application's writable `RETCODE` cell.
                    // Unaligned writes tolerate a buffer that is not naturally aligned.
                    unsafe { async_ret_code_ptr.write_unaligned(SQL_STILL_EXECUTING) };
                    SQL_SUCCESS
                }
                AsyncPoll::Done(return_code) => {
                    // SAFETY: as above.
                    unsafe { async_ret_code_ptr.write_unaligned(return_code) };
                    SQL_SUCCESS
                }
            }
        }
        _ => SQL_INVALID_HANDLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::async_exec::EntryFunction;
    use crate::odbc::attributes::CursorCapabilities;
    use crate::odbc::handles;

    fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
        assert!(storage.len() >= std::mem::size_of::<T>() + 1);
        let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
        unsafe { ptr.write_unaligned(init) };
        ptr
    }

    #[test]
    fn complete_async_writes_an_unaligned_return_code() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement
            .attributes()
            .set(
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON,
                CursorCapabilities::default(),
                false,
            )
            .expect("async on");
        assert!(statement.begin_async(EntryFunction::SqlExecDirect));

        let mut storage = [0u8; std::mem::size_of::<SQLRETURN>() + 1];
        let async_ret = unaligned_ptr::<SQLRETURN>(&mut storage, 0);
        // SAFETY: the statement token is live and `async_ret` is writable at
        // byte offset 1.
        let return_code =
            unsafe { SQLCompleteAsync(SQL_HANDLE_STMT, handles::to_handle(stmt.get()), async_ret) };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe { assert_eq!(async_ret.read_unaligned(), SQL_STILL_EXECUTING) };

        statement.finish_async(SQL_SUCCESS_WITH_INFO);
        let mut done_storage = [0u8; std::mem::size_of::<SQLRETURN>() + 1];
        let done_ret = unaligned_ptr::<SQLRETURN>(&mut done_storage, 0);
        // SAFETY: as above for the completed code.
        let return_code =
            unsafe { SQLCompleteAsync(SQL_HANDLE_STMT, handles::to_handle(stmt.get()), done_ret) };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe { assert_eq!(done_ret.read_unaligned(), SQL_SUCCESS_WITH_INFO) };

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
}
