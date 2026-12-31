use crate::odbc::convert::types::SQL_C_SLONG;
use crate::odbc::diag::DiagSink;
use crate::odbc::result_set::tests::{positioned, text_result};
use crate::odbc::{SQL_NULL_DATA, SQL_SUCCESS, SQLLEN, SQLPOINTER};
use flex_odbc_proto::{Cell, Page, Row};

/// A typed pointer into `storage` at byte offset 1, so it is unaligned
/// for any `T` with alignment greater than 1.
fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() > std::mem::size_of::<T>());
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

#[test]
fn get_data_length_or_indicator_tolerates_an_unaligned_pointer() {
    let diags = DiagSink::new();
    let mut result_set = positioned(
        text_result(4),
        Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: true,
                    ..Default::default()
                }],
            }],
            has_more: false,
            ..Default::default()
        },
    );
    let mut data = [0xAAu8; 4];
    let mut indicator_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
    let indicator = unaligned_ptr::<SQLLEN>(&mut indicator_buf, 0);

    // SAFETY: the fixed target is writable for its C type's size and the
    // indicator is a live SQLLEN at byte offset 1.
    let return_code = unsafe {
        result_set.get_data_defaults(
            &diags,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr() as SQLPOINTER,
            0,
            indicator,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert_eq!(indicator.read_unaligned(), SQL_NULL_DATA) };
    assert_eq!(data, [0xAA; 4], "a NULL cell leaves the data buffer alone");
}

#[test]
fn bind_offset_reads_an_unaligned_cell() {
    let mut storage = [0u8; std::mem::size_of::<isize>() + 1];
    let ptr = unaligned_ptr::<isize>(&mut storage, 8);
    assert_eq!(
        unsafe { crate::odbc::result_set::bind_offset(32, ptr as usize) },
        8
    );
    assert_eq!(
        unsafe { crate::odbc::result_set::bind_offset(0, ptr as usize) },
        0
    );
}
