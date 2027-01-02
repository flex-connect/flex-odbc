#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

const SQL_OV_ODBC2: usize = 2;
const SQL_FETCH_BOOKMARK: i16 = 8;
const SQL_ATTR_FETCH_BOOKMARK_PTR: i32 = 16;
/// `SQL_C_BOOKMARK` is the ODBC 2.x `SQL_C_ULONG` identifier.
const SQL_C_BOOKMARK: i16 = -18;

/// Allocate an environment, set its ODBC version, connect to the mock, and
/// allocate one statement.
unsafe fn open_env(
    alloc: AllocHandleFn,
    set_env_attr: SetEnvAttrFn,
    driver_connect: DriverConnectFn,
    version: usize,
) -> (SqlHandle, SqlHandle, SqlHandle) {
    unsafe {
        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, version as *mut c_void, 0),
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
        (env, dbc, stmt)
    }
}

/// Free the statement, disconnect, and free the connection and environment.
unsafe fn close_env(
    free: FreeHandleFn,
    disconnect: DisconnectFn,
    env: SqlHandle,
    dbc: SqlHandle,
    stmt: SqlHandle,
) {
    unsafe {
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Fetch every row and read its `DATA_TYPE` column.
unsafe fn read_type_codes(fetch: FetchFn, get_data: GetDataFn, stmt: SqlHandle) -> Vec<i32> {
    unsafe {
        let mut types = Vec::new();
        loop {
            let return_code = fetch(stmt);
            if return_code == SQL_NO_DATA {
                break;
            }
            assert_eq!(return_code, SQL_SUCCESS);
            let mut cell = [0u8; 4];
            let mut length: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    2,
                    SQL_C_SLONG,
                    cell.as_mut_ptr().cast(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            types.push(i32::from_le_bytes(cell));
        }
        types
    }
}

/// Fetch every row and read its `DATA_TYPE` and `COLUMN_SIZE` columns.
unsafe fn read_type_codes_and_sizes(
    fetch: FetchFn,
    get_data: GetDataFn,
    stmt: SqlHandle,
) -> Vec<(i32, i32)> {
    unsafe {
        let mut rows = Vec::new();
        loop {
            let return_code = fetch(stmt);
            if return_code == SQL_NO_DATA {
                break;
            }
            assert_eq!(return_code, SQL_SUCCESS);
            let mut data_type = [0u8; 4];
            let mut length: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    2,
                    SQL_C_SLONG,
                    data_type.as_mut_ptr().cast(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            let mut column_size = [0u8; 4];
            assert_eq!(
                get_data(
                    stmt,
                    3,
                    SQL_C_SLONG,
                    column_size.as_mut_ptr().cast(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            rows.push((
                i32::from_le_bytes(data_type),
                i32::from_le_bytes(column_size),
            ));
        }
        rows
    }
}

/// `SQLGetTypeInfo` through the real DLL with the capability withheld: the
/// host-local fallback catalog, the open cursor gate, the valid-but-unsupported
/// empty result, and the invalid type.
#[test]
fn get_type_info_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    // Withhold `supports_type_info` so the call stays host-local (ADR 0026
    // decision 6); the sidecar-backed path is pinned separately below.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_TYPE_INFO", "0");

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
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_type_info: Symbol<'_, GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 32];
    let mut indicator: isize = 0;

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

        // SQL_ALL_TYPES opens a 19-column catalog with the eighteen basic
        // rows; a second call over the open cursor is 24000.
        assert_eq!((get_type_info)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!((get_type_info)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // The first row is SQL_WVARCHAR (-9) and its name is "wvarchar".
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"wvarchar\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // An individual basic type returns only its own row.
        assert_eq!((get_type_info)(stmt, 4), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (7, &b"integer\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        // A consumed fixed column answers SQL_NO_DATA and records it.
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_NO_DATA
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
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        // A fetch past the end records SQL_NO_DATA as the last return code.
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
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A valid but unsupported type is an empty 19-column result set.
        assert_eq!((get_type_info)(stmt, 101), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A value that is neither an ODBC type nor a driver type is HY004.
        assert_eq!((get_type_info)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY004"
        );

        // A stale handle is invalid; a null handle before any state is invalid.
        assert_eq!((get_type_info)(std::ptr::null_mut(), 0), SQL_INVALID_HANDLE);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!((get_type_info)(stmt, 0), SQL_INVALID_HANDLE);

        // SQLDisconnect invalidates a live statement's token.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!((get_type_info)(stmt, 0), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetTypeInfoW` through the real DLL with the capability withheld: the
/// identical 19-column host-local catalog, the eighteen rows, the
/// basic/unsupported/invalid `DataType` rules, the open-cursor gate, cleared
/// prepared state, ANSI parity, IRD metadata with a `SQL_C_WCHAR` target, the
/// shared function id, and invalid handles.
#[test]
fn get_type_info_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    // Withhold `supports_type_info` so the call stays host-local (ADR 0026
    // decision 6); the sidecar-backed path is pinned separately below.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_TYPE_INFO", "0");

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
    let get_type_info: Symbol<'_, GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    let get_type_info_w: Symbol<'_, GetTypeInfoWFn> =
        unsafe { library.get(b"SQLGetTypeInfoW\0") }.expect("SQLGetTypeInfoW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;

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

        // Reads the DATA_TYPE column of the current cursor, consuming it.
        let read_data_types = |statement: SqlHandle| -> Vec<i32> {
            let mut types = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut cell = [0u8; 4];
                let mut length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        2,
                        SQL_C_SLONG,
                        cell.as_mut_ptr().cast(),
                        0,
                        &mut length,
                    ),
                    SQL_SUCCESS
                );
                types.push(i32::from_le_bytes(cell));
            }
            types
        };

        // 1. `SQL_ALL_TYPES` installs the 19 columns and the eighteen rows in
        // DATA_TYPE order; the first TYPE_NAME is `wvarchar`.
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"wvarchar\0"[..]));
        let mut all_types = vec![-9];
        all_types.extend(read_data_types(stmt));
        assert_eq!(
            all_types,
            vec![
                -9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93
            ]
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. An individual basic type returns only its own row.
        assert_eq!((get_type_info_w)(stmt, 4), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut type_name = [0u8; 32];
        let mut type_name_length: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                type_name.as_mut_ptr() as *mut c_void,
                type_name.len() as isize,
                &mut type_name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!((type_name_length, &type_name[..8]), (7, &b"integer\0"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. A valid but unsupported type is an empty 19-column result set
        // with row count 0.
        assert_eq!((get_type_info_w)(stmt, 101), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. An invalid type is HY004 and leaves the statement usable.
        assert_eq!((get_type_info_w)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY004"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. An open cursor is 24000 before DataType validation.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears the prepared state, so SQLExecute is
        // HY010.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 7. ANSI parity: identical columns, DATA_TYPE sequence, and
        // TYPE_NAME.
        assert_eq!((get_type_info)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"wvarchar\0"[..]));
        let mut ansi_types = vec![-9];
        ansi_types.extend(read_data_types(stmt));
        assert_eq!(ansi_types, all_types);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. IRD metadata and wide access via SQL_C_WCHAR, proving the wide
        // form is a C target, not a wider result set.
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = -1;
        let mut nullable: i16 = -1;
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
            SQL_SUCCESS
        );
        assert_eq!(name_length, 9);
        assert_eq!(&name[..10], b"TYPE_NAME\0");
        assert_eq!((data_type, column_size, nullable), (12, 128, 0));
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
        assert_eq!(&name[..10], b"DATA_TYPE\0");
        assert_eq!((data_type, nullable), (5, 0));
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
            SQL_SUCCESS
        );
        assert_eq!(&name[..12], b"COLUMN_SIZE\0");
        assert_eq!((data_type, nullable), (4, 1));
        let mut attribute: isize = 0;
        assert_eq!(
            col_attribute(
                stmt,
                2,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut attribute,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute, 5);
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut attribute,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        // 16 bytes of UTF-16LE ("wvarchar", no terminator) and the terminator
        // pair follows.
        let expected_wide: Vec<u8> = "wvarchar"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(indicator, 16);
        assert_eq!(&value[..expected_wide.len()], &expected_wide[..]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. SQL_API_SQLGETTYPEINFO (47) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 47, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 10. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            (get_type_info_w)(std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!((get_type_info_w)(dbc, 0), SQL_INVALID_HANDLE);
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(dropped, 0), SQL_INVALID_HANDLE);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetTypeInfo` and `SQLGetTypeInfoW` through the real DLL against the
/// mock's default `supports_type_info` advertisement: both entrypoints send
/// `get_type_info` and install the backend's 15-row ODBC 3.x table.
#[test]
fn get_type_info_sidecar_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let report = temp.path().join("report.log");
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_type_info: Symbol<'_, GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    let get_type_info_w: Symbol<'_, GetTypeInfoWFn> =
        unsafe { library.get(b"SQLGetTypeInfoW\0") }.expect("SQLGetTypeInfoW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");

    let type_info_requests = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_type_info")
            .count()
    };

    let expected_types = vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 12, 91, 92, 93];

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;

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

        let read_types = |statement: SqlHandle| -> Vec<i32> {
            let mut types = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut cell = [0u8; 4];
                let mut length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        2,
                        SQL_C_SLONG,
                        cell.as_mut_ptr().cast(),
                        0,
                        &mut length,
                    ),
                    SQL_SUCCESS
                );
                types.push(i32::from_le_bytes(cell));
            }
            types
        };

        // ANSI entrypoint installs the backend's 15-row ODBC 3.x table.
        assert_eq!((get_type_info)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(read_types(stmt), expected_types);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // The wide entrypoint shares the sidecar path and the same result set.
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(read_types(stmt), expected_types);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(type_info_requests(), 2);

        // 14. Valid-unsupported codes return an empty 19-column result set
        // with row count 0.
        for code in [101_i16, -80, 144, 6, -6] {
            assert_eq!((get_type_info_w)(stmt, code), SQL_SUCCESS, "type {code}");
            assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
            assert_eq!(count, 19);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            let mut rows: isize = -1;
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 15. An invalid type is HY004 from the backend and preserves the
        // prepared state.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY004"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetTypeInfoW` through the real DLL against the mock's mode-driven
/// sidecar-backed scenarios: ODBC 2.x, distinct multi-page, backend failure,
/// missing result, malformed page, timeout, cancel, transport failure, static
/// bookmarks, and a warning reply.
#[test]
fn get_type_info_w_sidecar_modes_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let report = temp.path().join("report.log");
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_type_info_w: Symbol<'_, GetTypeInfoWFn> =
        unsafe { library.get(b"SQLGetTypeInfoW\0") }.expect("SQLGetTypeInfoW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let fetch_scroll: Symbol<'_, FetchScrollFn> =
        unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
    let cancel: Symbol<'_, CancelFn> = unsafe { library.get(b"SQLCancel\0") }.expect("SQLCancel");

    let report_text = || std::fs::read_to_string(&report).unwrap_or_default();
    let type_info_requests = || -> usize {
        report_text()
            .lines()
            .filter(|line| *line == "request get_type_info")
            .count()
    };
    let fetch_requests = || -> usize {
        report_text()
            .lines()
            .filter(|line| *line == "request fetch")
            .count()
    };
    let wait_for_type_info_requests = |at_least: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if type_info_requests() >= at_least {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {at_least} get_type_info requests: {}",
                report_text()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    let expected_odbc3 = vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 12, 91, 92, 93];
    let expected_odbc2 = vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12];
    let mut count: i16 = -1;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // 12. ODBC 2.x table: 15 rows (12 + 9/10/11), approximate-numeric
        // COLUMN_SIZE 24/53, no host remap.
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, SQL_OV_ODBC2);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        let rows_and_sizes = read_type_codes_and_sizes(*fetch, *get_data, stmt);
        assert_eq!(
            rows_and_sizes
                .iter()
                .map(|(data_type, _)| *data_type)
                .collect::<Vec<_>>(),
            expected_odbc2
        );
        let size_of = |data_type: i32| {
            rows_and_sizes
                .iter()
                .find(|(candidate, _)| *candidate == data_type)
                .map(|(_, size)| *size)
        };
        assert_eq!(size_of(7), Some(24));
        assert_eq!(size_of(8), Some(53));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        close_env(*free, *disconnect, env, dbc, stmt);

        // 13. Distinct multi-page table: the driver-specific code and >500
        // rows; SQLFetch past the first page sends FetchRequest.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-distinct");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let fetches_before = fetch_requests();
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        let types = read_type_codes(*fetch, *get_data, stmt);
        assert_eq!(types.len(), 15 + 520);
        assert_eq!(&types[..15], expected_odbc3.as_slice());
        assert!(types[15..].iter().all(|data_type| *data_type == 5000));
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert!(
            fetch_requests() > fetches_before,
            "the second page must be fetched: {}",
            report_text()
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 16. Backend failure maps its SQLSTATE and preserves prepared state.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "42000");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 17. Missing Result is HY000 and clears local state.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-no-result");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY000"
        );
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 18. Malformed page is HY000 and clears local state.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-malformed-page");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY000"
        );
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 19. A missed query deadline is HYT00 and clears local state.
        env_guard.set("MOCK_SIDECAR_MODE", "hang-get-type-info");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_QUERY_TIMEOUT,
                std::ptr::dangling_mut::<c_void>(),
                0
            ),
            SQL_SUCCESS
        );
        let released_before = report_count(&report, "hold released get_type_info");
        let started = Instant::now();
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the query deadline took {:?}",
            started.elapsed()
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HYT00"
        );
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        wait_for_report_count(
            &report,
            "hold released get_type_info",
            released_before + 1,
            Duration::from_secs(10),
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 20. An in-flight cancel answered HY008 clears local state.
        env_guard.set("MOCK_SIDECAR_MODE", "cancel-get-type-info");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        let before = type_info_requests();
        let released_before = report_count(&report, "hold released get_type_info");
        let stmt_token = stmt as usize;
        let thread = std::thread::spawn(move || {
            let loaded = common::library();
            let get_type_info_w: Symbol<'_, GetTypeInfoWFn> =
                loaded.get(b"SQLGetTypeInfoW\0").expect("SQLGetTypeInfoW");
            (get_type_info_w)(stmt_token as SqlHandle, 0)
        });
        wait_for_type_info_requests(before + 1);
        assert_eq!((cancel)(stmt), SQL_SUCCESS, "the cancel is acknowledged");
        assert_eq!(
            thread.join().expect("the get_type_info_w thread finishes"),
            SQL_ERROR,
            "the cancelled get_type_info_w fails"
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY008"
        );
        wait_for_report_count(
            &report,
            "hold released get_type_info",
            released_before + 1,
            Duration::from_secs(10),
        );
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 21. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"08S01"
        );
        env_guard.remove("MOCK_SIDECAR_MODE");
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);

        // 22. Static cursor and bookmarks read Row.bookmark.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-static");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_STATIC as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut bookmark = [0u8; 4];
        let mut indicator: isize = 0;
        assert_eq!(
            (bind_col)(
                stmt,
                0,
                SQL_C_BOOKMARK,
                bookmark.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 4);
        assert_eq!(u32::from_le_bytes(bookmark), 1);
        let mut bookmark_cell = 2u32.to_le_bytes();
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_FETCH_BOOKMARK_PTR,
                bookmark_cell.as_mut_ptr().cast(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!((fetch_scroll)(stmt, SQL_FETCH_BOOKMARK, 1), SQL_SUCCESS);
        assert_eq!(u32::from_le_bytes(bookmark), 3);
        let mut name = [0u8; 32];
        let mut name_length: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                name.as_mut_ptr().cast(),
                name.len() as isize,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..4], b"bit\0");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);

        // 23. A warning reply installs the catalog and returns the warning.
        env_guard.set("MOCK_SIDECAR_MODE", "type-info-warn");
        let (env, dbc, stmt) = open_env(*alloc, *set_env_attr, *driver_connect, 3);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(read_type_codes(*fetch, *get_data, stmt), expected_odbc3);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        close_env(*free, *disconnect, env, dbc, stmt);
    }
}
