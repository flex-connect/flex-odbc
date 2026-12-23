#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// `SQLTables` through the real DLL: the sidecar-backed five-column catalog,
/// the wildcard filter, the open-cursor gate, and the empty result set.
#[test]
fn tables_through_the_dll() {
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
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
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

        // All filters null: the five-column sample catalog.
        assert_eq!(
            (tables)(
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
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // TABLE_NAME is column 3.
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..10]), (9, &b"customers\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A wildcard table filter selects one row; the open cursor blocks a
        // second call with 24000.
        let mut pattern = b"c%\0".to_vec();
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (tables)(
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
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // SQL_TRUE treats the three names as identifiers: folding and
        // trailing spaces, quoted case-sensitive literals, literal `%`, and
        // HY009 for a null identifier.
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
        assert_eq!(
            (tables)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                schema.as_mut_ptr(),
                -3,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..10]), (9, &b"customers\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut quoted = b"\"CUSTOMERS\"\0".to_vec();
        let mut lower_catalog = b"flex_odbc_test\0".to_vec();
        let mut lower_schema = b"dbo\0".to_vec();
        assert_eq!(
            (tables)(
                stmt,
                lower_catalog.as_mut_ptr(),
                -3,
                lower_schema.as_mut_ptr(),
                -3,
                quoted.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut wildcard = b"%\0".to_vec();
        assert_eq!(
            (tables)(
                stmt,
                lower_catalog.as_mut_ptr(),
                -3,
                lower_schema.as_mut_ptr(),
                -3,
                wildcard.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                lower_schema.as_mut_ptr(),
                -3,
                lower_catalog.as_mut_ptr(),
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

        // A null handle is invalid; disconnect invalidates a live statement.
        assert_eq!(
            (tables)(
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
            (tables)(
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

/// `SQLTablesW` through the real DLL: UTF-16LE filters, `SQLWCHAR`-counted
/// name lengths, ANSI parity, the five-column catalog result, the open-cursor
/// gate, and the inherited sidecar mappings.
#[test]
fn tables_w_through_the_dll() {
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
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let tables_w: Symbol<'_, TablesWFn> =
        unsafe { library.get(b"SQLTablesW\0") }.expect("SQLTablesW");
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

    // The mock reports one generic line per `get_tables` frame.
    let get_tables_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_tables")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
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

        // Reads the current cursor's TABLE_NAME values, consuming the cursor.
        let read_row_names = |statement: SqlHandle| -> Vec<String> {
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
                        3,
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

        // 1. All filters null: the five-column sample catalog.
        assert_eq!(
            tables_w(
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
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..10]), (9, &b"customers\0"[..]));
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..7]), (6, &b"orders\0"[..]));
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

        // 2. ANSI parity: the same five columns and TABLE_NAME values.
        let all_names = vec!["customers".to_owned(), "orders".to_owned()];
        assert_eq!(
            (tables)(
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
        assert_eq!(count, 5);
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Wildcard with `SQL_NTS`.
        let mut pattern = wide("c%");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `NameLength3` counts `SQLWCHAR` units: 2 selects `c%`.
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                2,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. Exact table name.
        let mut exact = wide("customers");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                exact.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. No match: a successful, empty result set with row count 0.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            tables_w(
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
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. An empty string matches only the empty name; null is
        // unconstrained.
        let mut empty = wide("");
        assert_eq!(
            tables_w(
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
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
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
            tables_w(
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
            tables_w(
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
            tables_w(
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
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. `TableType` is a value list; an empty list applies no
        // restriction.
        let mut table_type = wide("TABLE");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table_type.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut view = wide("'VIEW'");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                view.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_tables_frames();
        let mut bad = wide("x");
        assert_eq!(
            tables_w(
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
            tables_w(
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
            tables_w(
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
            tables_w(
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
        assert_eq!(get_tables_frames(), frames_before_negative);

        // 10. A null pointer ignores its length; only a non-null pointer's
        // length is checked.
        assert_eq!(
            tables_w(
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
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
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
            tables_w(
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
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(
            tables_w(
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
            tables_w(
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

        // 13. One `get_tables` frame for a successful call, none for HY090.
        let frames_before = get_tables_frames();
        assert_eq!(
            tables_w(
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
        let frames_after = get_tables_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            tables_w(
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
        assert_eq!(get_tables_frames(), frames_after);

        // 14. A `tables-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "tables-fail");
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
            tables_w(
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
            tables_w(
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

        // 16. `SQL_API_SQLTABLES` (54) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 54, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 16b. Under effective SQL_TRUE the wide entrypoint treats the three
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
        assert_eq!(
            tables_w(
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
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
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
            tables_w(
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
            tables_w(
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
            tables_w(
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
            tables_w(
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

/// `SQLPrimaryKeys` through the real DLL: the six-column catalog, the
/// `customers`/`orders` keys, literal (non-pattern) matching, the required
/// `TableName` and length gates, the open-cursor and prepared-state rules, and
/// the sidecar rejection/transport mappings.
#[test]
fn primary_keys_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let env_guard = EnvGuard::new();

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
    let primary_keys: Symbol<'_, PrimaryKeysFn> =
        unsafe { library.get(b"SQLPrimaryKeys\0") }.expect("SQLPrimaryKeys");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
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
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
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

        // 1. `customers`: the six reference columns and one key row.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "KEY_SEQ",
            "PK_NAME",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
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
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (9, &b"customers"[..]));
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
        assert_eq!((indicator, &value[..11]), (11, &b"customer_id"[..]));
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
        assert_eq!((indicator, &value[..4]), (4, &1_i32.to_le_bytes()[..]));
        assert_eq!(
            get_data(
                stmt,
                6,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (12, &b"PK_customers"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. `orders` returns the second table's key.
        let mut orders = b"orders\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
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
        assert_eq!((indicator, &value[..8]), (8, &b"order_id"[..]));
        assert_eq!(
            get_data(
                stmt,
                6,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (9, &b"PK_orders"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `c%` is literal, not a search pattern: successful empty result.
        let mut wildcard = b"c%\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. A null TableName is the reference's required-argument HY009.
        assert_eq!(
            (primary_keys)(
                stmt,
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

        // 6. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 7. An open cursor is 24000 and the open cursor is not replaced.
        let mut select = b"select customer_id from customers\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. A successful call clears prepared state: SQLExecute is HY010.
        assert_eq!((prepare)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 8b. SQL_TRUE treats all three names as identifiers: folding with
        // trailing spaces, quoted case-sensitive literals, literal `%`, and
        // HY009 for a null identifier.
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
            (primary_keys)(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_table.as_mut_ptr(),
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
        let mut quoted = b"\"CUSTOMERS\"\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                quoted.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut wildcard = b"%\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                metadata_schema.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // 9. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (primary_keys)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (primary_keys)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);

        // 10. A `primary-keys-fail` rejection keeps the sidecar's SQLSTATE.
        env_guard.set("MOCK_SIDECAR_MODE", "primary-keys-fail");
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
            (primary_keys)(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

        // 11. A dead sidecar is 08S01 and is shut down.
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
            (primary_keys)(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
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

/// `SQLPrimaryKeysW` through the real DLL: UTF-16LE literal filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the six-column catalog, the
/// required `TableName`, the open-cursor gate, prepared-state clearing, and
/// the inherited sidecar mappings.
#[test]
fn primary_keys_w_through_the_dll() {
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
    let primary_keys: Symbol<'_, PrimaryKeysFn> =
        unsafe { library.get(b"SQLPrimaryKeys\0") }.expect("SQLPrimaryKeys");
    let primary_keys_w: Symbol<'_, PrimaryKeysWFn> =
        unsafe { library.get(b"SQLPrimaryKeysW\0") }.expect("SQLPrimaryKeysW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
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

    // The mock reports one generic line per `get_primary_keys` frame.
    let get_primary_keys_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_primary_keys")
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

        // Reads one text column with ANSI SQLGetData.
        let read_text = |statement: SqlHandle, column: u16| -> String {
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
            let length = usize::try_from(indicator).expect("text length");
            String::from_utf8(buffer[..length].to_vec()).expect("utf8")
        };

        // Fetches one row and returns `(TABLE_NAME, COLUMN_NAME, KEY_SEQ,
        // PK_NAME)`, asserting the NULL catalog/schema sample columns.
        let read_key_row = |statement: SqlHandle| -> (String, String, i32, String) {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            let mut indicator: isize = 0;
            let mut scratch = [0u8; 4];
            for column in [1_u16, 2_u16] {
                assert_eq!(
                    get_data(
                        statement,
                        column,
                        SQL_C_CHAR,
                        scratch.as_mut_ptr() as *mut c_void,
                        scratch.len() as isize,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(indicator, SQL_NULL_DATA);
            }
            let table = read_text(statement, 3);
            let column = read_text(statement, 4);
            assert_eq!(
                get_data(
                    statement,
                    5,
                    SQL_C_SLONG,
                    scratch.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(indicator, 4);
            let key_seq = i32::from_le_bytes(scratch);
            let pk_name = read_text(statement, 6);
            (table, column, key_seq, pk_name)
        };

        // 1. `customers`: the six reference columns and one key row.
        let mut customers = wide("customers");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "KEY_SEQ",
            "PK_NAME",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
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
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        let customer_row = read_key_row(stmt);
        assert_eq!(
            customer_row,
            (
                "customers".to_owned(),
                "customer_id".to_owned(),
                1,
                "PK_customers".to_owned()
            )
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

        // 2. ANSI parity: the same six columns and the same key row.
        let mut customers_ansi = b"customers\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `orders` returns the second table's key.
        let mut orders = wide("orders");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_key_row(stmt),
            (
                "orders".to_owned(),
                "order_id".to_owned(),
                1,
                "PK_orders".to_owned()
            )
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `NameLength3` counts `SQLWCHAR` units: 9 selects `customers`.
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt).0, "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `c%` and `customer_` are literal, not search patterns: successful
        // empty results.
        let mut wildcard = wide("c%");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut underscore = wide("customer_");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                underscore.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. No match is a successful, empty six-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. An empty string is a literal empty name; null TableName is
        // HY009; a null catalog/schema is unconstrained.
        let mut empty = wide("");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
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

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. Catalog/schema filters are forwarded; the captured names select
        // the sample catalog, while null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            primary_keys_w(
                stmt,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. Required `TableName`: the null check precedes its length read but
        // follows the catalog read; no request is sent.
        let frames_before_required = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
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
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            primary_keys_w(
                stmt,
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
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(get_primary_keys_frames(), frames_before_required);

        // 10. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_primary_keys_frames(), frames_before_negative);

        // 11. A null catalog/schema pointer ignores its length.
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. An open cursor is 24000 before the filter reads and the
        // required-table check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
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
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 13. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 14. One `get_primary_keys` frame for a successful call, none for a
        // bad length or a null table.
        let frames_before = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_primary_keys_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_primary_keys_frames(), frames_after);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_primary_keys_frames(), frames_after);

        // 15. A `primary-keys-fail` rejection keeps the sidecar's SQLSTATE.
        // The mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "primary-keys-fail");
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
            primary_keys_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

        // 16. A dead sidecar is 08S01 and is shut down.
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
            primary_keys_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

        // 17. `SQL_API_SQLPRIMARYKEYS` (65) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 65, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 18. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            primary_keys_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            primary_keys_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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

/// `SQLForeignKeysW` mirrors the ANSI catalog function at the boundary: the six
/// name pointers are UTF-16LE and `NameLength1..6` count `SQLWCHAR` units.
#[test]
fn foreign_keys_w_through_the_dll() {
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
    let foreign_keys: Symbol<'_, ForeignKeysFn> =
        unsafe { library.get(b"SQLForeignKeys\0") }.expect("SQLForeignKeys");
    let foreign_keys_w: Symbol<'_, ForeignKeysWFn> =
        unsafe { library.get(b"SQLForeignKeysW\0") }.expect("SQLForeignKeysW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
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

    // The mock reports one generic line per `get_foreign_keys` frame; it never
    // echoes the filter values.
    let get_foreign_keys_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_foreign_keys")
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

        // Fetches one row and reads the fourteen reference columns. Text
        // columns are ANSI `SQL_C_CHAR`, the four numeric columns are
        // `SQL_C_SLONG`, and the NULL catalog/schema cells must be NULL.
        let read_row = |statement: SqlHandle| -> [Option<String>; 14] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            let mut row: [Option<String>; 14] = std::array::from_fn(|_| None);
            let mut indicator: isize = 0;
            for column in 1..=14u16 {
                if [1u16, 2, 5, 6].contains(&column) {
                    let mut scratch = [0u8; 4];
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_CHAR,
                            scratch.as_mut_ptr() as *mut c_void,
                            scratch.len() as isize,
                            &mut indicator,
                        ),
                        SQL_SUCCESS
                    );
                    assert_eq!(indicator, SQL_NULL_DATA);
                } else if [9u16, 10, 11, 14].contains(&column) {
                    let mut scratch = [0u8; 4];
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_SLONG,
                            scratch.as_mut_ptr() as *mut c_void,
                            0,
                            &mut indicator,
                        ),
                        SQL_SUCCESS
                    );
                    assert_eq!(indicator, 4);
                    row[usize::from(column - 1)] = Some(i32::from_le_bytes(scratch).to_string());
                } else {
                    let mut buffer = [0u8; 64];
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
                    let length = usize::try_from(indicator).expect("text length");
                    row[usize::from(column - 1)] =
                        Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"));
                }
            }
            row
        };

        let expected_row: [Option<String>; 14] = std::array::from_fn(|index| match index {
            0 | 1 | 4 | 5 => None,
            2 => Some("customers".to_owned()),
            3 => Some("customer_id".to_owned()),
            6 => Some("orders".to_owned()),
            7 => Some("customer_id".to_owned()),
            8..=10 => Some("1".to_owned()),
            11 => Some("FK_orders_customers".to_owned()),
            12 => Some("PK_customers".to_owned()),
            13 => Some("7".to_owned()),
            _ => unreachable!(),
        });

        let mut customers = wide("customers");
        let mut orders = wide("orders");

        // 1. Both tables: the fourteen reference columns and the sample pair.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 14);
        let expected_names = [
            "PKTABLE_CAT",
            "PKTABLE_SCHEM",
            "PKTABLE_NAME",
            "PKCOLUMN_NAME",
            "FKTABLE_CAT",
            "FKTABLE_SCHEM",
            "FKTABLE_NAME",
            "FKCOLUMN_NAME",
            "KEY_SEQ",
            "UPDATE_RULE",
            "DELETE_RULE",
            "FK_NAME",
            "PK_NAME",
            "DEFERRABILITY",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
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
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);

        // Diagnostics were cleared by the successful call.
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

        // 2. ANSI parity: the same fourteen columns and the same row.
        let mut customers_ansi = b"customers\0".to_vec();
        let mut orders_ansi = b"orders\0".to_vec();
        assert_eq!(
            (foreign_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders_ansi.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 14);
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. PK mode: a null FK table selects the referring foreign keys.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. FK mode: a null PK table selects the referenced primary keys.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `NameLength3`/`NameLength6` count SQLWCHAR units: 9 selects
        // `customers`, 6 selects `orders`. A byte reading would truncate.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2], Some("customers".to_owned()));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                6,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[6], Some("orders".to_owned()));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. All six names are literal, not search patterns.
        let mut wildcard = wide("c%");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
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
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut orders_pct = wide("orders%");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders_pct.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. No match is a successful, empty fourteen-column result.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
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
        assert_eq!(count, 14);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. Catalog/schema filters are forwarded; the captured names select
        // the sample catalog, while null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            foreign_keys_w(
                stmt,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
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
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut empty = wide("");
        assert_eq!(
            foreign_keys_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. `""` is a literal empty name; both null tables are HY009; a null
        // catalog/schema is unconstrained.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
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
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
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

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 10. Two null tables are HY009 even with a bad length on the table
        // itself, but a bad length on a non-null name is HY090: the six reads
        // precede the both-null check. Nothing is installed and no request is
        // sent.
        let frames_before_validation = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            foreign_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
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
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(get_foreign_keys_frames(), frames_before_validation);

        // 11. Each non-null name with a negative length is HY090, installs
        // nothing, and sends no request.
        let frames_before_negative = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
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
        assert_eq!(get_foreign_keys_frames(), frames_before_negative);

        // 12. A null catalog/schema pointer ignores its length.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 13. An open cursor is 24000 before the filter reads and the
        // both-null check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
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
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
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
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 14. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 15. One `get_foreign_keys` frame for a successful call, none for a
        // bad length or two null tables.
        let frames_before = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_foreign_keys_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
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
        assert_eq!(get_foreign_keys_frames(), frames_after);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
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
        assert_eq!(get_foreign_keys_frames(), frames_after);

        // 16. A `foreign-keys-fail` rejection keeps the sidecar's SQLSTATE.
        // The mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "foreign-keys-fail");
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
            foreign_keys_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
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
            foreign_keys_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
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

        // 18. `SQL_API_SQLFOREIGNKEYS` (60) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 60, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 18b. SQL_TRUE treats all six names as identifiers: folding with
        // trailing spaces, literal `%`, HY009 for any null name, and the
        // SQL_FALSE single-null table mode selector.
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
        let mut metadata_customers = wide("CUSTOMERS  ");
        let mut metadata_orders = wide("ORDERS  ");
        assert_eq!(
            foreign_keys_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_customers.as_mut_ptr(),
                -3,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut quoted_orders = wide("\"ORDERS\"");
        assert_eq!(
            foreign_keys_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_customers.as_mut_ptr(),
                -3,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                quoted_orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut wildcard = wide("%");
        assert_eq!(
            foreign_keys_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                wildcard.as_mut_ptr(),
                -3,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_customers.as_mut_ptr(),
                -3,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_orders.as_mut_ptr(),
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
        let mut literal_catalog = wide("flex_odbc_test");
        let mut literal_schema = wide("dbo");
        let mut literal_customers = wide("customers");
        assert_eq!(
            foreign_keys_w(
                stmt,
                literal_catalog.as_mut_ptr(),
                -3,
                literal_schema.as_mut_ptr(),
                -3,
                literal_customers.as_mut_ptr(),
                -3,
                literal_catalog.as_mut_ptr(),
                -3,
                literal_schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_customers.as_mut_ptr(),
                -3,
                metadata_catalog.as_mut_ptr(),
                -3,
                metadata_schema.as_mut_ptr(),
                -3,
                metadata_orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );

        // 19. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            foreign_keys_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            foreign_keys_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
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

/// `SQLTables` under `SQL_TRUE`: `TableType` is a value list, so `"TABLE"`,
/// null, and `SQL_ALL_TABLE_TYPES` (`"%"`) select the same rows as under
/// `SQL_FALSE`.
#[test]
fn tables_metadata_id_true_table_type_unaffected() {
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
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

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

        let row_count = |stmt: SqlHandle, metadata_id: usize, table_type: Option<&[u8]>| -> usize {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, metadata_id as *mut c_void, 0,),
                SQL_SUCCESS
            );
            let mut catalog = b"flex_odbc_test\0".to_vec();
            let mut schema = b"dbo\0".to_vec();
            let mut table = b"orders\0".to_vec();
            let mut table_type = table_type.map(|bytes| {
                let mut buffer = bytes.to_vec();
                buffer.push(0);
                buffer
            });
            let (table_type_ptr, table_type_length) = match table_type.as_mut() {
                Some(buffer) => (buffer.as_mut_ptr(), -3_i16),
                None => (std::ptr::null_mut(), 0_i16),
            };
            assert_eq!(
                (tables)(
                    stmt,
                    catalog.as_mut_ptr(),
                    -3,
                    schema.as_mut_ptr(),
                    -3,
                    table.as_mut_ptr(),
                    -3,
                    table_type_ptr,
                    table_type_length,
                ),
                SQL_SUCCESS
            );
            let mut count = 0;
            loop {
                match fetch(stmt) {
                    SQL_SUCCESS => count += 1,
                    SQL_NO_DATA => break,
                    other => panic!("SQLFetch returned {other}"),
                }
            }
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            count
        };

        for (table_type, expected) in [
            (None::<&[u8]>, 1),
            (Some(&b"TABLE"[..]), 1),
            (Some(&b"%"[..]), 1),
            (Some(&b"'VIEW'"[..]), 0),
        ] {
            assert_eq!(row_count(stmt, 1, table_type), expected);
            assert_eq!(row_count(stmt, 0, table_type), expected);
        }

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLTables("%", "", "")` under `SQL_TRUE` treats `%` as a literal catalog
/// identifier and returns zero rows; under `SQL_FALSE` it still enumerates the
/// catalog.
#[test]
fn tables_metadata_id_true_all_catalogs_literal() {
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
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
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

        let read_row = |stmt: SqlHandle| -> [Option<String>; 5] {
            let mut row: [Option<String>; 5] = [None, None, None, None, None];
            for (index, column) in (1_u16..=5).enumerate() {
                let mut buffer = [0u8; 64];
                let mut indicator: isize = 0;
                // SAFETY: live statement and writable buffers.
                assert_eq!(
                    get_data(
                        stmt,
                        column,
                        SQL_C_CHAR,
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as isize,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                row[index] = if indicator == SQL_NULL_DATA {
                    None
                } else {
                    let length = usize::try_from(indicator).expect("text length");
                    Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
                };
            }
            row
        };

        let mut catalog = b"%\0".to_vec();
        let mut empty_schema = b"\0".to_vec();
        let mut empty_table = b"\0".to_vec();

        // SQL_TRUE: `%` is a literal catalog identifier, so zero rows.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (tables)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                empty_schema.as_mut_ptr(),
                0,
                empty_table.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // SQL_FALSE: the SQL_ALL_CATALOGS enumeration.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            (tables)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                empty_schema.as_mut_ptr(),
                0,
                empty_table.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            read_row(stmt),
            [Some("flex_odbc_test".to_owned()), None, None, None, None]
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// A catalog call inherits the connection-level `SQL_TRUE`; a statement-level
/// override beats it in both directions and stays fixed when the connection
/// changes.
#[test]
fn metadata_id_scope_inherit_and_override_in_catalog() {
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
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut second: SqlHandle = std::ptr::null_mut();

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

        let read_row = |stmt: SqlHandle| -> [Option<String>; 5] {
            let mut row: [Option<String>; 5] = [None, None, None, None, None];
            for (index, column) in (1_u16..=5).enumerate() {
                let mut buffer = [0u8; 64];
                let mut indicator: isize = 0;
                // SAFETY: live statement and writable buffers.
                assert_eq!(
                    get_data(
                        stmt,
                        column,
                        SQL_C_CHAR,
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as isize,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                row[index] = if indicator == SQL_NULL_DATA {
                    None
                } else {
                    let length = usize::try_from(indicator).expect("text length");
                    Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
                };
            }
            row
        };

        let expected = |name: &str| {
            [
                Some("flex_odbc_test".to_owned()),
                Some("dbo".to_owned()),
                Some(name.to_owned()),
                Some("TABLE".to_owned()),
                None,
            ]
        };

        let rows = |stmt: SqlHandle, catalog: &[u8], schema: &[u8], table: &[u8]| {
            let mut catalog = catalog.to_vec();
            let mut schema = schema.to_vec();
            let mut table = table.to_vec();
            catalog.push(0);
            schema.push(0);
            table.push(0);
            assert_eq!(
                (tables)(
                    stmt,
                    catalog.as_mut_ptr(),
                    -3,
                    schema.as_mut_ptr(),
                    -3,
                    table.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            let mut rows = Vec::new();
            loop {
                match fetch(stmt) {
                    SQL_SUCCESS => rows.push(read_row(stmt)),
                    SQL_NO_DATA => break,
                    other => panic!("SQLFetch returned {other}"),
                }
            }
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            rows
        };

        // Inherit connection-level SQL_TRUE.
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"FLEX_ODBC_TEST", b"DBO", b"CUSTOMERS"),
            [expected("customers")]
        );

        // Statement-level SQL_FALSE overrides it and keeps pattern matching.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"flex_odbc_test", b"dbo", b"order_"),
            [expected("orders")]
        );

        // A later connection change does not change the overridden statement.
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"flex_odbc_test", b"dbo", b"order_"),
            [expected("orders")]
        );

        // A statement-level SQL_TRUE overrides a SQL_FALSE connection.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(
                second,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(second, b"FLEX_ODBC_TEST", b"DBO", b"CUSTOMERS"),
            [expected("customers")]
        );

        assert_eq!(free(SQL_HANDLE_STMT, second), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Representative wide form (`SQLPrimaryKeysW`) under `SQL_TRUE`: UTF-16LE
/// identifiers fold case-insensitively with trailing spaces, delimited values
/// are case-sensitive literals, `%` is literal, `NameLength3` counts
/// `SQLWCHAR` units, and a null identifier is `HY009`.
#[test]
fn wide_metadata_id_true_identifier_semantics() {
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
    let primary_keys_w: Symbol<'_, PrimaryKeysWFn> =
        unsafe { library.get(b"SQLPrimaryKeysW\0") }.expect("SQLPrimaryKeysW");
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
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );

        let read_text = |statement: SqlHandle, column: u16| -> String {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            // SAFETY: live statement and writable buffers.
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
            let length = usize::try_from(indicator).expect("text length");
            String::from_utf8(buffer[..length].to_vec()).expect("utf8")
        };

        let call =
            |catalog: Option<&str>, schema: Option<&str>, table: &str, length: i16| -> SqlReturn {
                let mut catalog = catalog.map(wide);
                let mut schema = schema.map(wide);
                let mut table = wide(table);
                let (catalog_ptr, catalog_len) = match catalog.as_mut() {
                    Some(buffer) => (buffer.as_mut_ptr(), -3_i16),
                    None => (std::ptr::null_mut(), 0_i16),
                };
                let (schema_ptr, schema_len) = match schema.as_mut() {
                    Some(buffer) => (buffer.as_mut_ptr(), -3_i16),
                    None => (std::ptr::null_mut(), 0_i16),
                };
                primary_keys_w(
                    stmt,
                    catalog_ptr,
                    catalog_len,
                    schema_ptr,
                    schema_len,
                    table.as_mut_ptr(),
                    length,
                )
            };

        // Folding, trailing spaces, and UTF-16LE input.
        assert_eq!(
            call(Some("FLEX_ODBC_TEST  "), Some("DBO  "), "CUSTOMERS  ", -3,),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Delimited identifiers are case-sensitive literals.
        assert_eq!(
            call(
                Some("\"flex_odbc_test\""),
                Some("\"dbo\""),
                "\"customers\"",
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            call(
                Some("\"FLEX_ODBC_TEST\""),
                Some("\"dbo\""),
                "\"customers\"",
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // `%` in TableName is literal, not a wildcard.
        assert_eq!(
            call(Some("flex_odbc_test"), Some("dbo"), "%", -3),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // NameLength3 counts SQLWCHAR units: 9 selects "CUSTOMERS".
        assert_eq!(
            call(Some("flex_odbc_test"), Some("dbo"), "CUSTOMERS", 9),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Null CatalogName/SchemaName identifiers are HY009.
        assert_eq!(call(None, Some("dbo"), "customers", -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            call(Some("flex_odbc_test"), None, "customers", -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
