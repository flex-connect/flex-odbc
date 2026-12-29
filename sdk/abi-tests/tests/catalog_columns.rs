#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// `SQLColumns` through the real DLL: the sidecar-backed 18-column catalog,
/// the table/column filters, the open-cursor gate, and the empty result set.
#[test]
fn columns_through_the_dll() {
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
    let columns: Symbol<'_, ColumnsFn> =
        unsafe { library.get(b"SQLColumns\0") }.expect("SQLColumns");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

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

        // All filters null: the sample catalog's 18-column result set.
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // COLUMN_NAME is column 4 and DATA_TYPE is column 5.
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (11, &b"customer_id\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A table filter selects that table's columns; a table + column filter
        // selects one row. The open cursor blocks a second call with 24000.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let mut rows = 0;
        while fetch(stmt) == SQL_SUCCESS {
            rows += 1;
        }
        assert_eq!(rows, 7, "customers has seven columns");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut name = b"name\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // SQL_TRUE treats all four names as identifiers: folding with trailing
        // spaces, quoted case-sensitive literals, literal `%`, and HY009 for a
        // null identifier.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut catalog = b"FLEX_ODBC_TEST  \0".to_vec();
        let mut schema = b"DBO  \0".to_vec();
        let mut table = b"CUSTOMERS  \0".to_vec();
        let mut column = b"CUSTOMER_ID  \0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                schema.as_mut_ptr(),
                -3,
                table.as_mut_ptr(),
                -3,
                column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (11, &b"customer_id\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut lower_catalog = b"flex_odbc_test\0".to_vec();
        let mut lower_schema = b"dbo\0".to_vec();
        let mut lower_table = b"customers\0".to_vec();
        let mut lower_column = b"customer_id\0".to_vec();
        let mut quoted = b"\"CUSTOMERS\"\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                lower_catalog.as_mut_ptr(),
                -3,
                lower_schema.as_mut_ptr(),
                -3,
                quoted.as_mut_ptr(),
                -3,
                lower_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut wildcard = b"%\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                lower_catalog.as_mut_ptr(),
                -3,
                lower_schema.as_mut_ptr(),
                -3,
                lower_table.as_mut_ptr(),
                -3,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                lower_schema.as_mut_ptr(),
                -3,
                lower_table.as_mut_ptr(),
                -3,
                lower_column.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // A null handle is invalid; disconnect invalidates a live statement.
        assert_eq!(
            (columns)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLColumnsW` through the real DLL: UTF-16LE filters, `SQLWCHAR`-counted
/// name lengths, ANSI parity, the eighteen-column catalog, the open-cursor
/// gate, and the inherited sidecar mappings.
#[test]
fn columns_w_through_the_dll() {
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
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let columns: Symbol<'_, ColumnsFn> =
        unsafe { library.get(b"SQLColumns\0") }.expect("SQLColumns");
    let columns_w: Symbol<'_, ColumnsWFn> =
        unsafe { library.get(b"SQLColumnsW\0") }.expect("SQLColumnsW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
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
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

    // The mock reports one generic line per `get_columns` frame.
    let get_columns_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_columns")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;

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

        // Reads each row's (TABLE_NAME, COLUMN_NAME), consuming the cursor.
        let read_pairs = |statement: SqlHandle| -> Vec<(String, String)> {
            let mut pairs = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut pair = Vec::new();
                for column in [3_u16, 4_u16] {
                    let mut name = [0u8; 32];
                    let mut name_length: isize = 0;
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_CHAR,
                            name.as_mut_ptr() as *mut c_void,
                            name.len() as isize,
                            &mut name_length,
                        ),
                        SQL_SUCCESS
                    );
                    let text_length = usize::try_from(name_length).expect("text length");
                    pair.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
                }
                pairs.push((pair[0].clone(), pair[1].clone()));
            }
            pairs
        };

        // Reads each row's COLUMN_NAME, consuming the cursor.
        let read_columns = |statement: SqlHandle| -> Vec<String> {
            let mut names = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut name = [0u8; 32];
                let mut name_length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        4,
                        SQL_C_CHAR,
                        name.as_mut_ptr() as *mut c_void,
                        name.len() as isize,
                        &mut name_length,
                    ),
                    SQL_SUCCESS
                );
                let text_length = usize::try_from(name_length).expect("text length");
                names.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
            }
            names
        };

        // 1. All filters null: the sample catalog's eighteen columns.
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 32];
        let mut indicator: isize = 0;
        // COLUMN_NAME is column 4 and DATA_TYPE is column 5.
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (11, &b"customer_id\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        // Finish the first row, then read the remaining pairs.
        let mut first_row = Vec::new();
        {
            let mut name = [0u8; 32];
            let mut name_length: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    3,
                    SQL_C_CHAR,
                    name.as_mut_ptr() as *mut c_void,
                    name.len() as isize,
                    &mut name_length,
                ),
                SQL_SUCCESS
            );
            let text_length = usize::try_from(name_length).expect("text length");
            first_row.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
        }
        let mut all_pairs = vec![(first_row.remove(0), "customer_id".to_owned())];
        all_pairs.extend(read_pairs(stmt));
        assert_eq!(all_pairs.len(), 14);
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

        // 2. ANSI parity: the same eighteen columns and fourteen pairs.
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Table filter selects that table's seven columns.
        let mut customers = wide("customers");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        let customer_pairs = read_pairs(stmt);
        assert_eq!(customer_pairs.len(), 7);
        assert!(customer_pairs.iter().all(|(table, _)| table == "customers"));
        assert_eq!(customer_pairs[0].1, "customer_id");
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Table + column filter selects one row.
        let mut name = wide("name");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_pairs(stmt),
            vec![("customers".to_owned(), "name".to_owned())]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `NameLength4` counts `SQLWCHAR` units: 2 selects `c%`.
        let mut c_pattern = wide("c%");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                c_pattern.as_mut_ptr(),
                2,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_columns(stmt),
            vec![
                "customer_id".to_owned(),
                "country".to_owned(),
                "created_at".to_owned(),
                "credit_limit".to_owned(),
            ]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. Column wildcard `%e%` selects the five columns containing `e`.
        let mut e_pattern = wide("%e%");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                e_pattern.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_columns(stmt),
            vec![
                "customer_id".to_owned(),
                "name".to_owned(),
                "created_at".to_owned(),
                "credit_limit".to_owned(),
                "active".to_owned(),
            ]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. No match: a successful, empty eighteen-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. An empty string matches only the empty name; null is
        // unconstrained.
        let mut empty = wide("");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_columns_frames();
        let mut bad = wide("x");
        assert_eq!(
            columns_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_columns_frames(), frames_before_negative);

        // 10. A null pointer ignores its length; only a non-null pointer's
        // length is checked.
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An open cursor is 24000 before the length checks.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful catalog call clears the prepared state.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 13. One `get_columns` frame for a successful call, none for HY090.
        let frames_before = get_columns_frames();
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_columns_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_columns_frames(), frames_after);

        // 14. A `columns-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "columns-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 15. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 16. `SQL_API_SQLCOLUMNS` (40) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 40, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 16b. Under effective SQL_TRUE the wide entrypoint treats the four
        // names as identifiers: folding with trailing spaces and null HY009.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut metadata_catalog = wide("FLEX_ODBC_TEST  ");
        let mut metadata_schema = wide("DBO  ");
        let mut metadata_table = wide("CUSTOMERS  ");
        let mut metadata_column = wide("CUSTOMER_ID  ");
        assert_eq!(
            columns_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_table.as_mut_ptr(),
                -3,
                metadata_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            columns_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            columns_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
}
