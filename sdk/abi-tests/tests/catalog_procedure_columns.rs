#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// `SQLProcedureColumns` through the real DLL: the nineteen-column catalog,
/// the sample `@RETURN_VALUE` rows, the literal catalog versus the
/// schema/procedure/column patterns, the negative-length gate, the open-cursor
/// and prepared-state rules, the supported-function id, and the invalid-handle
/// mappings.
#[test]
fn procedure_columns_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedure_columns: Symbol<'_, ProcedureColumnsFn> =
        unsafe { library.get(b"SQLProcedureColumns\0") }.expect("SQLProcedureColumns");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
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

        // 0. SQL_API_SQLPROCEDURECOLUMNS (66) is supported.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLPROCEDURECOLUMNS, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 1. Unfiltered: the nineteen-column catalog and both sample rows.
        assert_eq!(
            (procedure_columns)(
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
        assert_eq!(count, 19);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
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
        assert_eq!(&name[..13], b"PROCEDURE_CAT");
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
        assert_eq!(indicator, SQL_NULL_DATA);
        for (column, expected) in [
            (2, &b"dbo"[..]),
            (3, &b"usp_customers"[..]),
            (4, &b"@RETURN_VALUE"[..]),
        ] {
            assert_eq!(
                get_data(
                    stmt,
                    column,
                    SQL_C_CHAR,
                    value.as_mut_ptr() as *mut c_void,
                    value.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&value[..expected.len()], expected, "column {column}");
            assert_eq!(indicator, expected.len() as isize, "column {column}");
        }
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
        let column_type = i32::from_ne_bytes(value[..4].try_into().expect("i32 bytes"));
        assert_eq!(column_type, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog is literal, not a search pattern.
        let mut percent = b"fl%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                percent.as_mut_ptr(),
                -3,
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
        assert_eq!(count, 19);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The schema, procedure, and column names are search patterns.
        let mut schema = b"d%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_pattern = b"usp_customer_\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut column_pattern = b"@RETURN%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                column_pattern.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. A negative length other than SQL_NTS is HY090.
        let mut negative = b"usp_customers\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                negative.as_mut_ptr(),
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

        // 5. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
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
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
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
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 6b. SQL_TRUE treats all four names as identifiers: empty catalog
        // matches the absent sample catalog, folding with trailing spaces,
        // quoted literals, literal `%`, and null HY009.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut empty_catalog = [0u8; 1];
        let mut metadata_schema = b"DBO  \0".to_vec();
        let mut metadata_procedure = b"USP_CUSTOMERS  \0".to_vec();
        let mut metadata_column = b"@return_value  \0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                empty_catalog.as_mut_ptr(),
                0,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_procedure.as_mut_ptr(),
                -3,
                metadata_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut quoted_schema = b"\"dbo\"\0".to_vec();
        let mut quoted_procedure = b"\"usp_orders\"\0".to_vec();
        let mut quoted_column = b"\"@RETURN_VALUE\"\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                empty_catalog.as_mut_ptr(),
                0,
                quoted_schema.as_mut_ptr(),
                -3,
                quoted_procedure.as_mut_ptr(),
                -3,
                quoted_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut lower_schema = b"dbo\0".to_vec();
        let mut wildcard_procedure = b"usp_%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                empty_catalog.as_mut_ptr(),
                0,
                lower_schema.as_mut_ptr(),
                -3,
                wildcard_procedure.as_mut_ptr(),
                -3,
                quoted_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                lower_schema.as_mut_ptr(),
                -3,
                metadata_procedure.as_mut_ptr(),
                -3,
                metadata_column.as_mut_ptr(),
                -3,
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

        // 7. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (procedure_columns)(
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
            (procedure_columns)(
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
            (procedure_columns)(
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
            (procedure_columns)(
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

/// `SQLProcedureColumnsW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the nineteen-column catalog,
/// the nullable filters, the open-cursor gate, prepared-state clearing, and the
/// inherited sidecar mappings.
#[test]
fn procedure_columns_w_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedure_columns: Symbol<'_, ProcedureColumnsFn> =
        unsafe { library.get(b"SQLProcedureColumns\0") }.expect("SQLProcedureColumns");
    let procedure_columns_w: Symbol<'_, ProcedureColumnsWFn> =
        unsafe { library.get(b"SQLProcedureColumnsW\0") }.expect("SQLProcedureColumnsW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_procedure_columns` frame.
    let get_procedure_columns_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_procedure_columns")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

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

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Reads one numeric column as `SQL_C_SLONG`; a NULL cell is `None`.
        let read_number = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 4];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_SLONG,
                    buffer.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            assert_eq!(indicator, 4);
            Some(i32::from_ne_bytes(buffer).to_string())
        };
        // Fetches one row as the nineteen reference columns.
        let read_row = |statement: SqlHandle| -> [Option<String>; 19] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            [
                read_text(statement, 1),
                read_text(statement, 2),
                read_text(statement, 3),
                read_text(statement, 4),
                read_number(statement, 5),
                read_number(statement, 6),
                read_text(statement, 7),
                read_number(statement, 8),
                read_number(statement, 9),
                read_number(statement, 10),
                read_number(statement, 11),
                read_number(statement, 12),
                read_text(statement, 13),
                read_text(statement, 14),
                read_number(statement, 15),
                read_number(statement, 16),
                read_number(statement, 17),
                read_number(statement, 18),
                read_text(statement, 19),
            ]
        };
        let expected = |values: [Option<&str>; 19]| -> [Option<String>; 19] {
            values.map(|value| value.map(|text| text.to_owned()))
        };

        let customers_row = expected([
            None,
            Some("dbo"),
            Some("usp_customers"),
            Some("@RETURN_VALUE"),
            Some("5"),
            Some("4"),
            Some("int"),
            Some("10"),
            Some("4"),
            Some("0"),
            Some("10"),
            Some("0"),
            None,
            None,
            Some("4"),
            None,
            None,
            Some("0"),
            Some("NO"),
        ]);
        let orders_row = expected([
            None,
            Some("dbo"),
            Some("usp_orders"),
            Some("@RETURN_VALUE"),
            Some("5"),
            Some("4"),
            Some("int"),
            Some("10"),
            Some("4"),
            Some("0"),
            Some("10"),
            Some("0"),
            None,
            None,
            Some("4"),
            None,
            None,
            Some("0"),
            Some("NO"),
        ]);

        // 1. All filters null: the nineteen-column catalog and both rows.
        assert_eq!(
            procedure_columns_w(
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
        assert_eq!(count, 19);
        let expected_names = [
            "PROCEDURE_CAT",
            "PROCEDURE_SCHEM",
            "PROCEDURE_NAME",
            "COLUMN_NAME",
            "COLUMN_TYPE",
            "DATA_TYPE",
            "TYPE_NAME",
            "COLUMN_SIZE",
            "BUFFER_LENGTH",
            "DECIMAL_DIGITS",
            "NUM_PREC_RADIX",
            "NULLABLE",
            "REMARKS",
            "COLUMN_DEF",
            "SQL_DATA_TYPE",
            "SQL_DATETIME_SUB",
            "CHAR_OCTET_LENGTH",
            "ORDINAL_POSITION",
            "IS_NULLABLE",
        ];
        let expected_types = [
            -9_i16, -9, -9, -9, 5, 5, -9, 4, 4, 5, 5, 5, 12, -9, 5, 5, 4, 4, 12,
        ];
        for (index, (expected_name, expected_type)) in
            expected_names.iter().zip(expected_types).enumerate()
        {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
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
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
            assert_eq!(data_type, expected_type);
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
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

        // 2. ANSI parity: the same nineteen columns and the same two rows.
        assert_eq!(
            procedure_columns(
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
        assert_eq!(count, 19);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Catalog filters are forwarded; a non-empty literal matches
        // nothing in the NULL-catalog sample, the empty literal denotes
        // procedures without a catalog (both sample procedures), and null is
        // unconstrained.
        let mut catalog_name = wide("flex_odbc_test");
        let mut catalog_percent = wide("fl%");
        for (pointer, length) in [
            (catalog_name.as_mut_ptr(), -3),
            (catalog_percent.as_mut_ptr(), -3),
        ] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    pointer,
                    length,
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
            assert_eq!(count, 19);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty = wide("");
        assert_eq!(
            procedure_columns_w(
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
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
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
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Schema is a search pattern.
        let mut schema_pattern = wide("d%");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut missing_schema = wide("no_such_schema_xyz");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                missing_schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. Procedure name is a search pattern; `_` is one character.
        let mut proc = wide("usp_customers");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_percent = wide("usp_%");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_percent.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_underscore = wide("usp_customer_");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_underscore.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut missing_proc = wide("no_such_proc_xyz");
        for (pointer, length) in [(missing_proc.as_mut_ptr(), -3), (empty.as_mut_ptr(), 0)] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    length,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 6. Column name is a search pattern.
        let mut column_percent = wide("@RETURN%");
        let mut column_underscore = wide("@RETURN_VALU_");
        for pointer in [column_percent.as_mut_ptr(), column_underscore.as_mut_ptr()] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    -3,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut missing_column = wide("no_such_column_xyz");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. `NameLength3` counts `SQLWCHAR` units: 13 selects
        // `usp_customers`. A byte reading would consume six or seven units
        // (`usp_cu...`) and return no rows.
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                13,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. A null pointer is unconstrained; an empty pattern matches only
        // the empty name.
        assert_eq!(
            procedure_columns_w(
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
            procedure_columns_w(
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
            procedure_columns_w(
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
            procedure_columns_w(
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
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on each non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_procedure_columns_frames();
        let mut bad = wide("x");
        let mut good_column = wide("@RETURN_VALUE");
        assert_eq!(
            procedure_columns_w(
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
            procedure_columns_w(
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
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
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
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                good_column.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_procedure_columns_frames(), frames_before_negative);

        // 10. A null pointer ignores its length.
        assert_eq!(
            procedure_columns_w(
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
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. An open cursor is 24000 before the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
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
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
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

        // 13. One `get_procedure_columns` frame for a successful call, none for
        // a bad length.
        let frames_before = get_procedure_columns_frames();
        assert_eq!(
            procedure_columns_w(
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
        let frames_after = get_procedure_columns_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_procedure_columns_frames(), frames_after);

        // 14. A `procedure-columns-fail` rejection keeps the sidecar's
        // SQLSTATE. The mock reads its mode at spawn, so this needs a fresh
        // environment.
        env_guard.set("MOCK_SIDECAR_MODE", "procedure-columns-fail");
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
            procedure_columns_w(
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
            procedure_columns_w(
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

        // 16. `SQL_API_SQLPROCEDURECOLUMNS` (66) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLPROCEDURECOLUMNS, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            procedure_columns_w(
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
            procedure_columns_w(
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
            procedure_columns_w(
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
            procedure_columns_w(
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
