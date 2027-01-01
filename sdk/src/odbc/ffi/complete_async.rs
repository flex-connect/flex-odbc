//! `SQLCompleteAsync`: the statement-level asynchronous completion poll.

use crate::odbc::handles::{self, AsyncPoll};
use crate::odbc::*;

use super::common::{DbcCtx, StmtCtx, guard_with_handle_allow_poisoned};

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
            guard_with_handle_allow_poisoned(handle_type, handle, || {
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
#[path = "tests/complete_async.rs"]
mod tests;
