#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

#[test]
fn describe_col_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // The second column of the two-column select describes its metadata.
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe_col(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], b"name\0");
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // A three-byte buffer truncates to "na" with 01004 and the full length.
        let mut small = [0u8; 3];
        assert_eq!(
            describe_col(
                stmt,
                2,
                small.as_mut_ptr(),
                small.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&small[..], b"na\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // Bookmark 0 and a column past the end are invalid descriptor indexes.
        assert_eq!(
            describe_col(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe_col(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn describe_col_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let describe_col_w: Symbol<'_, DescribeColWFn> =
        unsafe { library.get(b"SQLDescribeColW\0") }.expect("SQLDescribeColW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;
    let mut name = [0xABCDu16; 64];
    let mut name_length: i16 = sentinel;
    let mut data_type: i16 = sentinel;
    let mut column_size: usize = usize::MAX;
    let mut decimal_digits: i16 = sentinel;
    let mut nullable: i16 = sentinel;

    // SAFETY: the caller supplies the writable output pointers for each call.
    let describe = |statement: SqlHandle,
                    column_number: u16,
                    column_name: *mut u16,
                    buffer_length: i16,
                    name_length: *mut i16,
                    data_type: *mut i16,
                    column_size: *mut usize,
                    decimal_digits: *mut i16,
                    nullable: *mut i16| {
        // SAFETY: forwarded from the caller; the driver guards a null name and
        // each null output pointer.
        unsafe {
            describe_col_w(
                statement,
                column_number,
                column_name,
                buffer_length,
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            )
        }
    };

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Before any execution the call is a function-sequence error.
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. Column 1 of the two-column select: the length is 11 WCHAR units,
        // not 22 bytes.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 11);
        assert_eq!(&name[..12], wide("customer_id").as_slice());
        assert_eq!(data_type, 4);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 3. Column 2 is `SQL_WVARCHAR`; `ColumnSizePtr` stays a character
        // count.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 4. A prepared credit-limit select describes from the prepared IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 12);
        assert_eq!(&name[..13], wide("credit_limit").as_slice());
        assert_eq!(data_type, 3);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 2);
        assert_eq!(nullable, 0);

        // 5. A three-unit buffer copies "na" + NUL and reports the full count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        name.fill(0xABCD);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                3,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..3], wide("na").as_slice());
        assert_eq!(name[3], 0xABCD);
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 6. An eight-unit buffer copies seven WCHARs, so the copy is counted in
        // units, not bytes.
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                8,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 11);
        assert_eq!(&name[..8], wide("custome").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 7. A one-unit buffer writes only the NUL and still warns.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(name[0], 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. A zero length leaves the buffer untouched and succeeds.
        name.fill(0xABCD);
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                0,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 9. The successful call cleared the prior truncation diagnostic.
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // 10. A negative length is HY090 before any output is written.
        name.fill(0xABCD);
        name_length = sentinel;
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(name_length, sentinel);
        assert_eq!(data_type, sentinel);
        assert_eq!(column_size, usize::MAX);
        assert_eq!(decimal_digits, sentinel);
        assert_eq!(nullable, sentinel);

        // 11. The column index is checked before the buffer length.
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 12. Bookmark 0 and a column past the end are invalid descriptor
        // indexes.
        assert_eq!(
            describe(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 13. A null name buffer writes no name but still reports the length.
        assert_eq!(
            describe(
                stmt,
                2,
                std::ptr::null_mut(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 14. A null name-length pointer and null metadata pointers are
        // independently tolerated.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                std::ptr::null_mut(),
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], wide("name").as_slice());

        // 15. Closing the directly executed cursor discards the IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 16. A successful non-query reports 07005 before the index check.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );

        // 17. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            describe(
                std::ptr::null_mut(),
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            describe(
                dbc,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
                freed_stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn col_attribute_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut value: isize = 0;
    let mut name = [0u8; 64];
    let mut string_length: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // The numeric core of the INTEGER column and the count.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);
        // Numeric fields ignore the character arguments, so a negative buffer
        // length there succeeds.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);
        assert_eq!(
            col_attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 2);

        // The character name and its untruncated ANSI length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);
        assert_eq!(&name[..12], b"customer_id\0");

        // A four-byte buffer truncates to "cus" and reports 01004.
        let mut small = [0u8; 4];
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                small.as_mut_ptr().cast(),
                small.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(string_length, 11);
        assert_eq!(&small, b"cus\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // A null character buffer writes no text but still reports the length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn col_attribute_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let col_attribute_w: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttributeW\0") }.expect("SQLColAttributeW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;

    // Width-agnostic convenience wrappers around the wide entrypoint.
    let attribute = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     character: *mut u16,
                     buffer_length: i16,
                     string_length: *mut i16,
                     numeric: *mut isize| {
        // SAFETY: forwarded from the caller; the driver guards null pointers.
        unsafe {
            col_attribute_w(
                statement,
                column,
                field,
                character.cast(),
                buffer_length,
                string_length,
                numeric,
            )
        }
    };
    let numeric = |statement: SqlHandle, column: u16, field: u16| -> isize {
        let mut value: isize = isize::MIN;
        assert_eq!(
            attribute(
                statement,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        value
    };
    let character = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     buffer_length: i16|
     -> (i16, [u16; 64], i16) {
        let mut buffer = [0xABCDu16; 64];
        let mut length: i16 = sentinel;
        let return_code = attribute(
            statement,
            column,
            field,
            buffer.as_mut_ptr(),
            buffer_length,
            &mut length,
            std::ptr::null_mut(),
        );
        (return_code, buffer, length)
    };
    let no_diagnostic = |statement: SqlHandle| {
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        // SAFETY: buffers are sized for the call.
        assert_eq!(
            unsafe {
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    statement,
                    1,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut message_length,
                )
            },
            SQL_NO_DATA
        );
    };

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Before any execution the call is a function-sequence error, even
        // for the count.
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. The INTEGER and WVARCHAR columns expose the captured numeric core
        // and informational fields.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NULLABLE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_DISPLAY_SIZE), 11);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNSIGNED), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UPDATABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SEARCHABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CASE_SENSITIVE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_AUTO_UNIQUE_VALUE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_FIXED_PREC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNNAMED), 0);
        assert_eq!(numeric(stmt, 2, SQL_DESC_CONCISE_TYPE), -9);
        assert_eq!(numeric(stmt, 2, SQL_DESC_PRECISION), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_LENGTH), 64);
        assert_eq!(numeric(stmt, 2, SQL_COLUMN_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_OCTET_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_DISPLAY_SIZE), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_UNSIGNED), 1);
        assert_eq!(numeric(stmt, 2, SQL_DESC_SEARCHABLE), 3);
        assert_eq!(numeric(stmt, 2, SQL_DESC_NUM_PREC_RADIX), 0);

        // 3. COUNT ignores the column, the buffer length, and the character
        // pointer; a null numeric output is tolerated.
        let mut count: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 2);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 4. NAME reports bytes in the wide form and bytes in the ANSI form.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        let mut ansi_name = [0u8; 64];
        let mut ansi_length: i16 = sentinel;
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                ansi_name.as_mut_ptr().cast(),
                ansi_name.len() as i16,
                &mut ansi_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 11);
        assert_eq!(&ansi_name[..12], b"customer_id\0");

        // 5. Character fields report byte lengths; the source names are empty.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 6);
        assert_eq!(&buffer[..4], wide("int").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 16);
        assert_eq!(&buffer[..9], wide("nvarchar").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_PREFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 4);
        assert_eq!(&buffer[..3], wide("N'").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_SUFFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 2);
        assert_eq!(&buffer[..2], wide("'").as_slice());
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_LABEL, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        for field in [
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_CATALOG_NAME,
        ] {
            let (code, buffer, length) = character(stmt, 1, field, 64);
            assert_eq!(code, SQL_SUCCESS, "field {field}");
            assert_eq!(length, 0, "field {field}");
            assert_eq!(buffer[0], 0, "field {field}");
        }

        // 6. A prepared DECIMAL IRD reports its numeric fields and count 1.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 12);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 1);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 24);
        assert_eq!(&buffer[..13], wide("credit_limit").as_slice());

        // 7. Six bytes keeps `cu` + NUL and warns with the full byte count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 6);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..3], &[b'c' as u16, b'u' as u16, 0]);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. Twenty-two bytes truncates to ten units; 24 fits and clears the
        // prior warning.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 22);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..11], wide("customer_i").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 24);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        no_diagnostic(stmt);

        // 9. A zero length leaves the buffer untouched and succeeds.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 0);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        no_diagnostic(stmt);

        // 10. A negative character buffer length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, -2);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An odd byte length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 7);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 12. A numeric field ignores the character arguments entirely.
        let mut value: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);

        // 13. The field check precedes the buffer length.
        assert_eq!(
            attribute(
                stmt,
                1,
                9999,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // 14. The column index precedes both the field and the buffer length.
        assert_eq!(
            attribute(
                stmt,
                3,
                9999,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                3,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                0,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 15. A non-query reports count 0 and 07005 before the index check.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 0);
        for column in [1, 3] {
            assert_eq!(
                attribute(
                    stmt,
                    column,
                    SQL_DESC_CONCISE_TYPE,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"07005"
            );
        }

        // 16. Null output pointers are independently tolerated.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let mut text = [0xABCDu16; 64];
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                text.as_mut_ptr(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&text[..12], wide("customer_id").as_slice());
        let mut length: i16 = sentinel;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                &mut length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 22);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 17. A closed cursor discards the IRD for both close paths.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 18. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            attribute(
                std::ptr::null_mut(),
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            attribute(
                dbc,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                freed_stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLColAttribute`/`W` through the real DLL for the column detail fields:
/// numeric fields report the Part 3 fallbacks, character fields report
/// `StringLengthPtr` in bytes, and the wide form counts `BufferLength` in
/// bytes with pair-safe truncation and `HY090` on an odd byte length.
#[test]
fn column_detail_col_attribute_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let col_attribute_w: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttributeW\0") }.expect("SQLColAttributeW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        let mut sql = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);

        for (column, fields) in [
            (
                1,
                [
                    (SQL_DESC_UNSIGNED, 0),
                    (SQL_DESC_SEARCHABLE, 2),
                    (SQL_DESC_FIXED_PREC_SCALE, 0),
                    (SQL_DESC_UPDATABLE, 2),
                    (SQL_DESC_CASE_SENSITIVE, 0),
                    (SQL_DESC_AUTO_UNIQUE_VALUE, 0),
                    (SQL_DESC_NUM_PREC_RADIX, 10),
                ],
            ),
            (
                2,
                [
                    (SQL_DESC_UNSIGNED, 1),
                    (SQL_DESC_SEARCHABLE, 3),
                    (SQL_DESC_FIXED_PREC_SCALE, 0),
                    (SQL_DESC_UPDATABLE, 2),
                    (SQL_DESC_CASE_SENSITIVE, 0),
                    (SQL_DESC_AUTO_UNIQUE_VALUE, 0),
                    (SQL_DESC_NUM_PREC_RADIX, 0),
                ],
            ),
        ] {
            for (field, expected) in fields {
                let mut value: isize = -1;
                assert_eq!(
                    col_attribute(
                        stmt,
                        column,
                        field,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut value,
                    ),
                    SQL_SUCCESS,
                    "SQLColAttribute column {column} field {field}"
                );
                assert_eq!(value, expected, "column {column} field {field}");
                let mut wide_value: isize = -1;
                assert_eq!(
                    col_attribute_w(
                        stmt,
                        column,
                        field,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut wide_value,
                    ),
                    SQL_SUCCESS,
                    "SQLColAttributeW column {column} field {field}"
                );
                assert_eq!(wide_value, expected, "wide column {column} field {field}");
            }
        }

        let mut ansi = [0u8; 64];
        let mut ansi_length: i16 = -1;
        for (field, expected) in [
            (SQL_DESC_TYPE_NAME, &b"nvarchar"[..]),
            (SQL_DESC_LOCAL_TYPE_NAME, &b"nvarchar"[..]),
            (SQL_DESC_CATALOG_NAME, &b""[..]),
            (SQL_DESC_SCHEMA_NAME, &b""[..]),
            (SQL_DESC_TABLE_NAME, &b""[..]),
            (SQL_DESC_BASE_TABLE_NAME, &b""[..]),
            (SQL_DESC_BASE_COLUMN_NAME, &b""[..]),
        ] {
            ansi.fill(0xAA);
            assert_eq!(
                col_attribute(
                    stmt,
                    2,
                    field,
                    ansi.as_mut_ptr().cast(),
                    ansi.len() as i16,
                    &mut ansi_length,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS,
                "field {field}"
            );
            assert_eq!(ansi_length as usize, expected.len(), "field {field}");
            assert_eq!(&ansi[..expected.len()], expected, "field {field}");
            assert_eq!(ansi[expected.len()], 0, "field {field}");
        }

        let mut wide_buffer = [0xABCDu16; 64];
        let mut wide_length: i16 = -1;
        for (field, expected) in [
            (SQL_DESC_TYPE_NAME, &b"nvarchar"[..]),
            (SQL_DESC_LOCAL_TYPE_NAME, &b"nvarchar"[..]),
            (SQL_DESC_TABLE_NAME, &b""[..]),
            (SQL_DESC_BASE_TABLE_NAME, &b""[..]),
        ] {
            wide_buffer.fill(0xABCD);
            assert_eq!(
                col_attribute_w(
                    stmt,
                    2,
                    field,
                    wide_buffer.as_mut_ptr().cast(),
                    (wide_buffer.len() * 2) as i16,
                    &mut wide_length,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS,
                "field {field}"
            );
            let expected_units: Vec<u16> = std::str::from_utf8(expected)
                .expect("ASCII")
                .encode_utf16()
                .collect();
            assert_eq!(
                wide_length as usize,
                expected_units.len() * 2,
                "field {field}"
            );
            assert_eq!(
                &wide_buffer[..expected_units.len()],
                expected_units.as_slice(),
                "field {field}"
            );
            assert_eq!(wide_buffer[expected_units.len()], 0, "field {field}");
        }

        // Six bytes keep two units plus the NUL and report the full 16-byte
        // count; an odd byte length is HY090.
        wide_buffer.fill(0xABCD);
        assert_eq!(
            col_attribute_w(
                stmt,
                2,
                SQL_DESC_TYPE_NAME,
                wide_buffer.as_mut_ptr().cast(),
                6,
                &mut wide_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_length, 16);
        assert_eq!(&wide_buffer[..3], &[b'n' as u16, b'v' as u16, 0]);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        assert_eq!(
            col_attribute_w(
                stmt,
                2,
                SQL_DESC_TYPE_NAME,
                wide_buffer.as_mut_ptr().cast(),
                7,
                &mut wide_length,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
