use super::*;

/// A typed pointer into `storage` at byte offset 1, so it is unaligned
/// for any `T` with alignment greater than 1. Tests must not dereference
/// it as `&T`; they write and read with `write_unaligned`/`read_unaligned`.
fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(
        storage.len() > std::mem::size_of::<T>(),
        "storage must hold T plus a 1-byte offset"
    );
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

#[test]
fn diag_field_header_fields_tolerate_unaligned_app_pointers() {
    let env = handles::alloc_env();
    let handle = handles::to_handle(env.get());
    let env_object = handles::get_env(env).expect("env");
    env_object.diags().set("28000", 7, "login failed");

    let mut number_buf = [0u8; std::mem::size_of::<SQLINTEGER>() + 1];
    let number = unaligned_ptr::<SQLINTEGER>(&mut number_buf, -1);
    // SAFETY: `number` is a writable SQLINTEGER cell at byte offset 1.
    unsafe {
        assert_eq!(
            SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                0,
                SQL_DIAG_NUMBER,
                number.cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number.read_unaligned(), 1);
    }

    let mut aligned_return: SQLRETURN = 0;
    let mut return_buf = [0u8; std::mem::size_of::<SQLRETURN>() + 1];
    let return_code = unaligned_ptr::<SQLRETURN>(&mut return_buf, 0);
    // SAFETY: as above for SQL_DIAG_RETURNCODE; the aligned cell is the
    // oracle for the unaligned write.
    unsafe {
        assert_eq!(
            SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut aligned_return as *mut SQLRETURN).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                0,
                SQL_DIAG_RETURNCODE,
                return_code.cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code.read_unaligned(), aligned_return);
    }

    let mut native_buf = [0u8; std::mem::size_of::<SQLINTEGER>() + 1];
    let native = unaligned_ptr::<SQLINTEGER>(&mut native_buf, -1);
    let mut length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let length = unaligned_ptr::<SQLSMALLINT>(&mut length_buf, -1);
    let mut state = [0u8; 6];
    // SAFETY: `native` and `length` are writable at byte offset 1; `state`
    // is a 6-byte SQLSTATE buffer.
    unsafe {
        assert_eq!(
            SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                1,
                SQL_DIAG_NATIVE,
                native.cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(native.read_unaligned(), 7);
        assert_eq!(
            SQLGetDiagField(
                SQL_HANDLE_ENV,
                handle,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                state.len() as SQLSMALLINT,
                length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length.read_unaligned(), SQL_STATE_LEN as SQLSMALLINT);
    }
    assert_eq!(&state[..5], b"28000");

    assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
}
