use super::*;
use crate::odbc::async_exec::EntryFunction;
use crate::odbc::attributes::CursorCapabilities;
use crate::odbc::handles;

fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() > std::mem::size_of::<T>());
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
