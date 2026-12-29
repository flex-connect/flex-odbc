#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// `SQLColumnPrivileges` through the real DLL: the eight-column catalog, the
/// required table name, the literal catalog/schema/table names versus the
/// column pattern, the negative-length gate, the open-cursor and
/// prepared-state rules, and the invalid-handle mappings.
#[test]
fn column_privileges_through_the_dll() {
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
    let column_privileges: Symbol<'_, ColumnPrivilegesFn> =
        unsafe { library.get(b"SQLColumnPrivileges\0") }.expect("SQLColumnPrivileges");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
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

        // 1. The required table: the eight-column catalog and its rows.
        let mut table = b"customers\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                4,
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
        assert_eq!(&name[..11], b"COLUMN_NAME");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // The sample catalog has no catalog, so TABLE_CAT is NULL.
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog, schema, and table names are literal values.
        let mut catalog = b"fl%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema = b"d%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut literal_table = b"custom%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                literal_table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The column name is a search pattern.
        let mut column = b"name\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. A null TableName is HY009.
        assert_eq!(
            (column_privileges)(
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
            *b"HY009"
        );

        // 5. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                column.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 6. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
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

        // 7. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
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

        // 7b. SQL_TRUE treats all four names as identifiers: folding with
        // trailing spaces, quoted literals, literal `%`, and null HY009.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut metadata_catalog = b"FLEX_ODBC_TEST  \0".to_vec();
        let mut metadata_schema = b"DBO  \0".to_vec();
        let mut metadata_table = b"CUSTOMERS  \0".to_vec();
        let mut metadata_column = b"CUSTOMER_ID  \0".to_vec();
        assert_eq!(
            (column_privileges)(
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
        let mut quoted_catalog = b"  \"flex_odbc_test\"  \0".to_vec();
        let mut quoted_schema = b"\"dbo\"\0".to_vec();
        let mut quoted_table = b"\"customers\"\0".to_vec();
        let mut quoted_column = b"\"active\"\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                quoted_catalog.as_mut_ptr(),
                -3,
                quoted_schema.as_mut_ptr(),
                -3,
                quoted_table.as_mut_ptr(),
                -3,
                quoted_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut lower_schema = b"dbo\0".to_vec();
        let mut lower_table = b"customers\0".to_vec();
        let mut wildcard_column = b"%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                lower_schema.as_mut_ptr(),
                -3,
                lower_table.as_mut_ptr(),
                -3,
                wildcard_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                lower_schema.as_mut_ptr(),
                -3,
                lower_table.as_mut_ptr(),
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

        // 8. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (column_privileges)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (column_privileges)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLColumnPrivilegesW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the eight-column catalog, the
/// required table name, the literal catalog/schema/table names versus the
/// column pattern, the nullable optional filters, the open-cursor gate,
/// prepared-state clearing, and the inherited sidecar mappings.
#[test]
fn column_privileges_w_through_the_dll() {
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
    let column_privileges: Symbol<'_, ColumnPrivilegesFn> =
        unsafe { library.get(b"SQLColumnPrivileges\0") }.expect("SQLColumnPrivileges");
    let column_privileges_w: Symbol<'_, ColumnPrivilegesWFn> =
        unsafe { library.get(b"SQLColumnPrivilegesW\0") }.expect("SQLColumnPrivilegesW");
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

    // The mock reports one generic line per `get_column_privileges` frame.
    let get_column_privileges_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_column_privileges")
            .count()
    };

    fn expected_row(column: &str, privilege: &str) -> [Option<String>; 8] {
        [
            None,
            Some("dbo".to_owned()),
            Some("customers".to_owned()),
            Some(column.to_owned()),
            Some("dbo".to_owned()),
            Some("dbo".to_owned()),
            Some(privilege.to_owned()),
            Some("YES".to_owned()),
        ]
    }
    fn expected_customers() -> Vec<[Option<String>; 8]> {
        let mut rows = Vec::new();
        for column in [
            "active",
            "country",
            "created_at",
            "credit_limit",
            "customer_id",
            "name",
            "rating",
        ] {
            for privilege in ["INSERT", "REFERENCES", "SELECT", "UPDATE"] {
                rows.push(expected_row(column, privilege));
            }
        }
        rows
    }
    fn expected_column(column: &str) -> Vec<[Option<String>; 8]> {
        ["INSERT", "REFERENCES", "SELECT", "UPDATE"]
            .iter()
            .map(|privilege| expected_row(column, privilege))
            .collect()
    }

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
        // Rolls the cursor to the end and collects the eight-column rows.
        let read_all = |statement: SqlHandle| -> Vec<[Option<String>; 8]> {
            let mut result = Vec::new();
            loop {
                let code = fetch(statement);
                if code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(code, SQL_SUCCESS);
                result.push([
                    read_text(statement, 1),
                    read_text(statement, 2),
                    read_text(statement, 3),
                    read_text(statement, 4),
                    read_text(statement, 5),
                    read_text(statement, 6),
                    read_text(statement, 7),
                    read_text(statement, 8),
                ]);
            }
            result
        };

        let mut customers = wide("customers");

        // 1. The eight-column catalog, its metadata, and cleared diagnostics.
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(count, 8);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "GRANTOR",
            "GRANTEE",
            "PRIVILEGE",
            "IS_GRANTABLE",
        ];
        let expected_types = [-9_i16, -9, -9, -9, -9, -9, 12, 12];
        let expected_nullable = [1_i16, 1, 0, 0, 1, 0, 0, 1];
        for (index, ((expected_name, expected_type), expected_null)) in expected_names
            .iter()
            .zip(expected_types)
            .zip(expected_nullable)
            .enumerate()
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
            assert_eq!(name_length as usize, expected_name.len());
            assert_eq!(data_type, expected_type);
            assert_eq!(nullable, expected_null);
        }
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

        // 2. The 28 `customers` rows, ordered by column then privilege.
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. ANSI parity: the same eight columns and 28 rows.
        let mut ansi_customers = b"customers\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                ansi_customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. The catalog is a literal value: the captured name selects the
        // sample catalog, while a pattern matches nothing. A null catalog is
        // unconstrained.
        let mut catalog = wide("flex_odbc_test");
        assert_eq!(
            column_privileges_w(
                stmt,
                catalog.as_mut_ptr(),
                -3,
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
        assert_eq!(count, 8);
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut pattern = wide("fl%");
        assert_eq!(
            column_privileges_w(
                stmt,
                pattern.as_mut_ptr(),
                -3,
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
        assert_eq!(count, 8);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut empty = wide("");
        assert_eq!(
            column_privileges_w(
                stmt,
                empty.as_mut_ptr(),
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
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. The schema is a literal value.
        let mut schema = wide("dbo");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        for text in ["d%", "no_such_schema_xyz"] {
            let mut schema = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    schema.as_mut_ptr(),
                    -3,
                    customers.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty_schema = wide("");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty_schema.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. The table is a literal value; `""` matches only the empty name.
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        for text in ["custom%", "no_such_table_xyz"] {
            let mut table = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty_table = wide("");
        for length in [0, -3] {
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    empty_table.as_mut_ptr(),
                    length,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 7. The column name is a search pattern; `_` matches one character.
        for (text, column_name) in [
            ("name", "name"),
            ("cust%", "customer_id"),
            ("ratin_", "rating"),
        ] {
            let mut column = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    customers.as_mut_ptr(),
                    -3,
                    column.as_mut_ptr(),
                    -3,
                ),
                SQL_SUCCESS
            );
            assert_eq!(read_all(stmt), expected_column(column_name));
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut no_column = wide("no_such_column_xyz");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                no_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. `NameLength3` counts SQLWCHAR units, not bytes.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. The required table name and the argument order.
        assert_eq!(
            column_privileges_w(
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
            *b"HY009"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        let mut x = wide("x");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                x.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                x.as_mut_ptr(),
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

        // 10. An empty string matches only the empty name; null is
        // unconstrained.
        assert_eq!(
            column_privileges_w(
                stmt,
                empty.as_mut_ptr(),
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
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
                stmt,
                x.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                x.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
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
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                x.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_column_privileges_frames(), frames_before_negative);

        // 12. A null optional pointer ignores its length; a null TableName is
        // still the required-name HY009.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let frames_before_null_table = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(get_column_privileges_frames(), frames_before_null_table);

        // 13. The open-cursor gate precedes the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 14. A successful wide call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 15. One `get_column_privileges` frame per successful call, none for a
        // bad length or a null table name.
        let frames_before = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(get_column_privileges_frames(), frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_column_privileges_frames(), frames_before + 1);
        assert_eq!(
            column_privileges_w(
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
        assert_eq!(get_column_privileges_frames(), frames_before + 1);

        // 16. A `column-privileges-fail` rejection keeps the sidecar's
        // SQLSTATE. The mock reads its mode at spawn, so this needs a fresh
        // environment.
        env_guard.set("MOCK_SIDECAR_MODE", "column-privileges-fail");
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
            column_privileges_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

        // 17. A dead sidecar is 08S01 and is shut down.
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
            column_privileges_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

        // 18. `SQL_API_SQLCOLUMNPRIVILEGES` (56) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCOLUMNPRIVILEGES, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 19. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            column_privileges_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            column_privileges_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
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
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
}
