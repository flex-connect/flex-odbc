use super::*;

fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() > std::mem::size_of::<T>());
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

#[test]
fn length_pointer_and_wide_nts_tolerate_unaligned_app_pointers() {
    let mut length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let length = unaligned_ptr::<SQLSMALLINT>(&mut length_buf, -1);
    let mut buffer = [0u8; 16];
    // SAFETY: `length` is a writable offset-1 SQLSMALLINT; `buffer` holds
    // 16 bytes.
    let return_code = unsafe { write_output_string(buffer.as_mut_ptr(), 16, "abc", length) };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert_eq!(length.read_unaligned(), 3) };
    assert_eq!(&buffer[..4], b"abc\0");

    let units: Vec<SQLWCHAR> = "DSN=mock\0".encode_utf16().collect();
    let byte_len = units.len() * std::mem::size_of::<SQLWCHAR>();
    let mut wide_buf = vec![0u8; byte_len + 1];
    // SAFETY: `wide_buf[1..]` is sized for the UTF-16 units.
    unsafe {
        std::ptr::copy_nonoverlapping(
            units.as_ptr().cast::<u8>(),
            wide_buf.as_mut_ptr().wrapping_add(1),
            byte_len,
        );
    }
    let wide_ptr = wide_buf.as_ptr().wrapping_add(1).cast::<SQLWCHAR>();
    // SAFETY: `wide_ptr` is an offset-1 UTF-16LE buffer with a NUL unit.
    let value = unsafe { read_wide_string(wide_ptr, SQL_NTS as SQLINTEGER) }.expect("read");
    assert_eq!(value, "DSN=mock");

    let empty_ptr = wide_buf.as_ptr().wrapping_add(1).cast::<SQLWCHAR>();
    // SAFETY: a zero-length wide read must not require alignment of the
    // (possibly unaligned) pointer.
    let empty = unsafe { read_wide_units(empty_ptr, 0) }.expect("empty");
    assert!(empty.is_empty());
}
