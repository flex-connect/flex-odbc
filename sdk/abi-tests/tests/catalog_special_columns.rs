#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// `SQLSpecialColumns` through the real DLL: the eight-column catalog, the
/// best-rowid primary-key row, the empty row-version and no-match results, the
/// `IdentifierType`/`TableName`/length gates, the open-cursor and
/// prepared-state rules, the invalid-handle mappings, and `SQLGetFunctions`.
#[test]
fn special_columns_through_the_dll() {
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
    let special_columns: Symbol<'_, SpecialColumnsFn> =
        unsafe { library.get(b"SQLSpecialColumns\0") }.expect("SQLSpecialColumns");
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
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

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

        // 1. `customers`: the eight columns and the best-rowid primary key.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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
        assert_eq!(&name[..5], b"SCOPE");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        macro_rules! numeric {
            ($column:expr, $expected:expr) => {{
                assert_eq!(
                    get_data(
                        stmt,
                        $column,
                        SQL_C_SLONG,
                        value.as_mut_ptr() as *mut c_void,
                        0,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(indicator, 4);
                assert_eq!(
                    i32::from_ne_bytes(value[..4].try_into().expect("i32 bytes")),
                    $expected
                );
            }};
        }
        numeric!(1, i32::from(SQL_SCOPE_CURROW));
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..11]), (11, &b"customer_id"[..]));
        numeric!(3, 4);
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
        assert_eq!((indicator, &value[..7]), (7, &b"INTEGER"[..]));
        numeric!(5, 10);
        numeric!(6, 4);
        numeric!(7, 0);
        numeric!(8, 1);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. `orders`: the second sample table's primary key.
        let mut orders = b"orders\0".to_vec();
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (8, &b"order_id"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `SQL_ROWVER` and a missing table are successful, empty cursors.
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_ROWVER,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. An invalid IdentifierType is HY097 before the request.
        assert_eq!(
            (special_columns)(
                stmt,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY097"
        );

        // 5. A null TableName is HY009.
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // 6. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 7. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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

        // 8. A successful call clears prepared state and opens a readable
        // cursor: metadata and fetch read it, then SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 4);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 8b. SQL_TRUE treats all three names as identifiers: folding with
        // trailing spaces, quoted literal, literal `%`, and null HY009; an
        // invalid IdentifierType is still HY097 before any request.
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
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_table.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut quoted = b"\"CUSTOMERS\"\0".to_vec();
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                quoted.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut wildcard = b"%\0".to_vec();
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                wildcard.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            (special_columns)(
                stmt,
                99,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_table.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY097"
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // 9. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (special_columns)(
                std::ptr::null_mut(),
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (special_columns)(
                dbc,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (special_columns)(
                dropped,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );

        // 10. `SQL_API_SQLSPECIALCOLUMNS` (52) is reported as supported.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 52, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (special_columns)(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLSpecialColumnsW` through the real DLL: UTF-16LE literal filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the eight-column catalog,
/// the required `TableName`, the open-cursor gate, prepared-state clearing,
/// and the inherited sidecar mappings.
#[test]
fn special_columns_w_through_the_dll() {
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
    let special_columns: Symbol<'_, SpecialColumnsFn> =
        unsafe { library.get(b"SQLSpecialColumns\0") }.expect("SQLSpecialColumns");
    let special_columns_w: Symbol<'_, SpecialColumnsWFn> =
        unsafe { library.get(b"SQLSpecialColumnsW\0") }.expect("SQLSpecialColumnsW");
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

    // The mock reports one generic line per `get_special_columns` frame.
    let get_special_columns_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_special_columns")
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
        // Fetches one row as the eight reference columns.
        let read_row = |statement: SqlHandle| -> [Option<String>; 8] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            [
                read_number(statement, 1),
                read_text(statement, 2),
                read_number(statement, 3),
                read_text(statement, 4),
                read_number(statement, 5),
                read_number(statement, 6),
                read_number(statement, 7),
                read_number(statement, 8),
            ]
        };
        let expected = |values: [Option<&str>; 8]| -> [Option<String>; 8] {
            values.map(|value| value.map(|text| text.to_owned()))
        };
        let customers_row = expected([
            Some("0"),
            Some("customer_id"),
            Some("4"),
            Some("INTEGER"),
            Some("10"),
            Some("4"),
            Some("0"),
            Some("1"),
        ]);

        let mut customers = wide("customers");

        // 1. `customers`: the eight reference columns and the best-rowid key.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        let expected_names = [
            "SCOPE",
            "COLUMN_NAME",
            "DATA_TYPE",
            "TYPE_NAME",
            "COLUMN_SIZE",
            "BUFFER_LENGTH",
            "DECIMAL_DIGITS",
            "PSEUDO_COLUMN",
        ];
        for (index, expected_name) in expected_names.iter().enumerate() {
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
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(read_row(stmt), customers_row);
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

        // 2. ANSI parity: the same eight columns and the same row.
        let mut customers_ansi = b"customers\0".to_vec();
        assert_eq!(
            special_columns(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `orders` returns its primary-key column.
        let mut orders = wide("orders");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        let orders_row = read_row(stmt);
        assert_eq!(orders_row[1].as_deref(), Some("order_id"));
        assert_eq!(orders_row[2].as_deref(), Some("4"));
        assert_eq!(orders_row[4].as_deref(), Some("10"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `SQL_ROWVER` is a successful, empty cursor.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_ROWVER,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `SQL_SCOPE_TRANSACTION` is a successful empty result.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_TRANSACTION,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. `SQL_SCOPE_SESSION` is a successful empty result.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_SESSION,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. `SQL_NULLABLE` is accepted and returns the same primary-key row.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NULLABLE,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[1].as_deref(), Some("customer_id"));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. `NameLength3` counts `SQLWCHAR` units: 9 selects `customers`. A
        // byte reading would consume four units (`cust`) and return no rows.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. All three names are literals, not search patterns.
        let mut percent = wide("c%");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                percent.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut underscore = wide("order_");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                underscore.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 10. No match is a successful, empty eight-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. An empty string is a literal empty name; null TableName is
        // HY009; a null catalog/schema is unconstrained.
        let mut empty = wide("");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. Catalog/schema filters are forwarded; the captured names select
        // the sample catalog, while null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 13. Required `TableName`: the null check precedes its length read but
        // follows the catalog read; no request is sent.
        let frames_before_required = get_special_columns_frames();
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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
        assert_eq!(get_special_columns_frames(), frames_before_required);

        // 14. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_special_columns_frames();
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_special_columns_frames(), frames_before_negative);

        // 15. A null catalog/schema pointer ignores its length.
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 16. An invalid IdentifierType is HY097 before the filter reads.
        let frames_before_identifier = get_special_columns_frames();
        assert_eq!(
            special_columns_w(
                stmt,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY097"
        );
        assert_eq!(
            special_columns_w(
                stmt,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY097"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_special_columns_frames(), frames_before_identifier);

        // 17. An open cursor is 24000 before the filter reads and the
        // required-table check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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

        // 18. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 19. One `get_special_columns` frame for a successful call, none for
        // a bad length, an invalid identifier, or a null table.
        let frames_before = get_special_columns_frames();
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_special_columns_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(get_special_columns_frames(), frames_after);

        assert_eq!(
            special_columns_w(
                stmt,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(get_special_columns_frames(), frames_after);

        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_ERROR
        );
        assert_eq!(get_special_columns_frames(), frames_after);

        // 20. A `special-columns-fail` rejection keeps the sidecar's SQLSTATE.
        // The mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "special-columns-fail");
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
            special_columns_w(
                stmt2,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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

        // 21. A dead sidecar is 08S01 and is shut down.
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
            special_columns_w(
                stmt3,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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

        // 22. `SQL_API_SQLSPECIALCOLUMNS` (52) is shared by both symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 52, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 23. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            special_columns_w(
                std::ptr::null_mut(),
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            special_columns_w(
                dbc,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            special_columns_w(
                dropped,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            special_columns_w(
                stmt,
                SQL_BEST_ROWID,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_SCOPE_CURROW,
                SQL_NO_NULLS,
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
