use super::*;
use crate::odbc::binding::{NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding};
use crate::odbc::convert::types::{SQL_C_SLONG, SQL_INTEGER};

/// A typed pointer into `storage` at byte offset 1, so it is unaligned
/// for any `T` with alignment greater than 1.
fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() > std::mem::size_of::<T>());
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

/// A connected connection with one statement, so `SQLBindParameter` passes
/// its connection gate.
pub(super) fn connected_statement() -> (handles::EnvId, handles::DbcId, handles::StmtId) {
    let env = handles::alloc_env();
    let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
    handles::get_dbc(dbc).expect("dbc").mark_connected();
    let stmt = handles::alloc_stmt(dbc).expect("stmt");
    (env, dbc, stmt)
}

pub(super) fn free_connected_statement(
    env: handles::EnvId,
    dbc: handles::DbcId,
    stmt: handles::StmtId,
) {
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
fn describe_col_col_attribute_and_row_count_tolerate_unaligned_outputs() {
    let (env, dbc, stmt) = connected_statement();
    let statement = handles::get_stmt(stmt).expect("stmt");
    let column = crate::odbc::domain::Column {
        name: "id".to_owned(),
        type_code: i32::from(SQL_INTEGER),
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: Some(0),
        detail: None,
    };
    statement
        .ird()
        .materialize(std::slice::from_ref(&column))
        .expect("materialize");
    statement.mark_executed(7);

    let mut name = [0u8; 16];
    let mut name_length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let mut data_type_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let mut column_size_buf = [0u8; std::mem::size_of::<SQLULEN>() + 1];
    let mut decimal_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let mut nullable_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let name_length = unaligned_ptr::<SQLSMALLINT>(&mut name_length_buf, -1);
    let data_type = unaligned_ptr::<SQLSMALLINT>(&mut data_type_buf, -1);
    let column_size = unaligned_ptr::<SQLULEN>(&mut column_size_buf, 0);
    let decimal_digits = unaligned_ptr::<SQLSMALLINT>(&mut decimal_buf, -1);
    let nullable = unaligned_ptr::<SQLSMALLINT>(&mut nullable_buf, -1);
    // SAFETY: every output cell is a writable offset-1 buffer.
    let return_code = unsafe {
        SQLDescribeCol(
            handles::to_handle(stmt.get()),
            1,
            name.as_mut_ptr(),
            name.len() as SQLSMALLINT,
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe {
        assert_eq!(name_length.read_unaligned(), 2);
        assert_eq!(data_type.read_unaligned(), SQL_INTEGER);
        assert_eq!(column_size.read_unaligned(), 10);
        assert_eq!(decimal_digits.read_unaligned(), 0);
        assert_eq!(nullable.read_unaligned(), 0);
    }

    let mut attribute_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
    let attribute = unaligned_ptr::<SQLLEN>(&mut attribute_buf, -1);
    // SAFETY: the numeric output is a writable offset-1 SQLLEN.
    let return_code = unsafe {
        SQLColAttribute(
            handles::to_handle(stmt.get()),
            1,
            SQL_DESC_NULLABLE,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            attribute,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert_eq!(attribute.read_unaligned(), 0) };

    let ird = handles::to_handle(statement.descriptor_handles()[2]);
    let mut type_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let mut length_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
    let type_ptr = unaligned_ptr::<SQLSMALLINT>(&mut type_buf, -1);
    let length_ptr = unaligned_ptr::<SQLLEN>(&mut length_buf, -1);
    // SAFETY: SQLGetDescRec numeric outputs are writable offset-1 cells.
    let return_code = unsafe {
        SQLGetDescRec(
            ird,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            type_ptr,
            std::ptr::null_mut(),
            length_ptr,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe {
        assert_eq!(type_ptr.read_unaligned(), SQL_INTEGER);
        assert_eq!(length_ptr.read_unaligned(), 4);
    }

    let mut row_count_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
    let row_count = unaligned_ptr::<SQLLEN>(&mut row_count_buf, -1);
    // SAFETY: RowCountPtr is a writable offset-1 SQLLEN.
    let return_code = unsafe { SQLRowCount(handles::to_handle(stmt.get()), row_count) };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert_eq!(row_count.read_unaligned(), 7) };

    free_connected_statement(env, dbc, stmt);
}

#[test]
fn param_data_writes_an_unaligned_value_token() {
    let (env, dbc, stmt) = connected_statement();
    let statement = handles::get_stmt(stmt).expect("stmt");
    let token = 0xABCD_usize;
    statement.begin_data_at_execution(handles::DataAtExecutionState::new(
        handles::DataAtExecutionTarget::Prepared,
        vec![(
            1,
            ParameterBinding {
                value_type: SQL_C_SLONG,
                parameter_type: SQL_INTEGER,
                parameter_kind: 1,
                value: token,
                buffer_length: 0,
                indicator: 1,
                column_size: 0,
                decimal_digits: 0,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            },
        )],
        vec![1],
    ));

    let mut token_buf = [0u8; std::mem::size_of::<SQLPOINTER>() + 1];
    let value_ptr = unaligned_ptr::<SQLPOINTER>(&mut token_buf, 1 as SQLPOINTER);
    // SAFETY: the statement is live and `value_ptr` is a writable offset-1
    // SQLPOINTER cell.
    let return_code = unsafe { SQLParamData(handles::to_handle(stmt.get()), value_ptr) };
    assert_eq!(return_code, SQL_NEED_DATA);
    unsafe { assert_eq!(value_ptr.read_unaligned(), token as SQLPOINTER) };

    // The registry free does not gate SQL_NEED_DATA.
    free_connected_statement(env, dbc, stmt);
}

#[test]
fn get_cursor_name_writes_an_unaligned_length() {
    let (env, dbc, stmt) = connected_statement();
    let mut length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let name_length = unaligned_ptr::<SQLSMALLINT>(&mut length_buf, -1);
    // SAFETY: a null CursorName is allowed; NameLengthPtr is a writable
    // offset-1 SQLSMALLINT.
    let return_code = unsafe {
        SQLGetCursorName(
            handles::to_handle(stmt.get()),
            std::ptr::null_mut(),
            0,
            name_length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert!(name_length.read_unaligned() > 0) };
    free_connected_statement(env, dbc, stmt);
}

#[test]
fn num_params_writes_an_unaligned_parameter_count() {
    let (env, dbc, stmt) = connected_statement();
    let statement = handles::get_stmt(stmt).expect("stmt");
    statement.mark_prepared("select ?".to_owned(), Vec::new());

    let mut count_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
    let parameter_count = unaligned_ptr::<SQLSMALLINT>(&mut count_buf, -1);
    // SAFETY: the statement is prepared and `parameter_count` is a writable
    // offset-1 SQLSMALLINT.
    let return_code = unsafe { SQLNumParams(handles::to_handle(stmt.get()), parameter_count) };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe { assert_eq!(parameter_count.read_unaligned(), 1) };

    free_connected_statement(env, dbc, stmt);
}

#[test]
fn fetch_writes_unaligned_rows_fetched_and_row_status() {
    use flex_odbc_proto::{Cell, Column, Page, Row, Value, value};

    let (env, dbc, stmt) = connected_statement();
    let statement = handles::get_stmt(stmt).expect("stmt");
    let result = flex_odbc_proto::Result {
        columns: vec![Column {
            name: "id".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: true,
            nullability: None,
            detail: None,
        }],
    };
    let page = Page {
        rows: vec![Row {
            bookmark: 0,
            cells: vec![Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(1)),
                }),
            }],
        }],
        has_more: false,
        ..Default::default()
    };
    assert_eq!(
        install_result(&statement, result, page, 0, CursorType::ForwardOnly),
        SQL_SUCCESS
    );

    let mut rows_fetched_buf = [0u8; std::mem::size_of::<SQLULEN>() + 1];
    let mut status_buf = [0u8; std::mem::size_of::<SQLUSMALLINT>() + 1];
    let rows_fetched = unaligned_ptr::<SQLULEN>(&mut rows_fetched_buf, 99);
    let row_status = unaligned_ptr::<SQLUSMALLINT>(&mut status_buf, 0);
    handles::set_rows_fetched_ptr(statement.ird(), rows_fetched as usize);
    handles::set_row_status_ptr(statement.ird(), row_status as usize);

    // SAFETY: the statement is live and both output cells are writable
    // offset-1 buffers.
    let return_code = unsafe { SQLFetch(handles::to_handle(stmt.get())) };
    assert_eq!(return_code, SQL_SUCCESS);
    unsafe {
        assert_eq!(rows_fetched.read_unaligned(), 1);
        assert_eq!(row_status.read_unaligned(), SQL_ROW_SUCCESS);
    }

    // SAFETY: as above; the second fetch is SQL_NO_DATA and writes 0.
    let return_code = unsafe { SQLFetch(handles::to_handle(stmt.get())) };
    assert_eq!(return_code, SQL_NO_DATA);
    unsafe { assert_eq!(rows_fetched.read_unaligned(), 0) };

    free_connected_statement(env, dbc, stmt);
}
