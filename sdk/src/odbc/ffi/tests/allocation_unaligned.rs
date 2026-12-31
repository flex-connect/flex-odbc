use super::*;

fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() > std::mem::size_of::<T>());
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

#[test]
fn alloc_handle_writes_an_unaligned_output() {
    let mut storage = [0u8; std::mem::size_of::<SQLHANDLE>() + 1];
    let output = unaligned_ptr::<SQLHANDLE>(&mut storage, SQL_NULL_HANDLE);
    // SAFETY: `output` is a writable offset-1 SQLHANDLE cell.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, output) };
    assert_eq!(return_code, SQL_SUCCESS);
    let handle = unsafe { output.read_unaligned() };
    assert!(!handle.is_null());
    assert_eq!(
        unsafe { SQLFreeHandle(SQL_HANDLE_ENV, handle) },
        SQL_SUCCESS
    );
}
